//! Running modules: the engine, and the work and time that an invocation gets
//! (specs/021-extension-sandbox-host/research.md R1 to R5).

use std::fmt;
use std::num::NonZero;
use std::sync::Arc;
use std::thread::available_parallelism;
use std::time::Instant;

use application::extensions::{Call, Invocation, Sandbox, SandboxError, Spent, Surroundings};
use domain::extension::{Access, Ending, InvocationLimits};
use wasmi::{
    CompilationMode, Config, CustomFuelCosts, Engine, Error, Func, Module, OperatorCost, Store,
    TypedResumableCall, Val, WasmParams,
};

use crate::clock::Clock;
use crate::host::{Host, TAKEN, link};
use crate::offer::{Offered, Wanted, wanted};
use crate::places::{Held, Places};

/// The work of growing a memory or a table, which takes far longer than other instructions.
const GROW: u8 = 100;

/// Runs modules with `wasmi`.
#[derive(Debug)]
pub struct WasmSandbox {
    limits: InvocationLimits,
    places: Places,
}

impl Default for WasmSandbox {
    /// A sandbox with the limits of servers. No more run in it at once than there are processors: others
    /// would only take turns with them, and the engine's locks keep a processor busy while who holds one
    /// is paused.
    fn default() -> Self {
        let limits = InvocationLimits::STANDARD;
        let processors = available_parallelism().map_or(1, NonZero::get);
        Self {
            places: Places::new(limits.at_once.min(processors)),
            limits,
        }
    }
}

impl WasmSandbox {
    /// A sandbox with `limits`.
    #[must_use]
    pub fn new(limits: InvocationLimits) -> Self {
        Self {
            places: Places::new(limits.at_once),
            limits,
        }
    }
}

/// A module that is ready to run.
///
/// It has an engine of its own, as an engine keeps everything that it ever translated. Its clones share
/// both.
#[derive(Clone)]
pub struct PreparedModule {
    engine: Engine,
    module: Module,
    wanted: Arc<[Wanted]>,
    /// Whether it asks for the functions of each of [`GROUPS`], which cost every invocation if they are
    /// offered.
    asks: [bool; 8],
}

/// The modules of functions that are only offered to a module that asks for them: those of themes, those
/// that look for content, those that propose, that which emits, those of endpoints, those of services, that which reads settings, and that which decides about
/// the sitemap. [`Run::play`] offers them in this order.
const GROUPS: [&[&str]; 8] = [
    &crate::theme::MODULES,
    &crate::content::MODULES,
    &crate::proposals::MODULES,
    &crate::events::MODULES,
    &crate::endpoint::MODULES,
    &crate::services::MODULES,
    &crate::settings::MODULES,
    &crate::sitemap::MODULES,
];

impl fmt::Debug for PreparedModule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PreparedModule").finish_non_exhaustive()
    }
}

impl Sandbox for WasmSandbox {
    type Module = PreparedModule;

    fn prepare(&self, module: &[u8]) -> Result<Self::Module, SandboxError> {
        let engine = Engine::new(&config(&self.limits));
        Module::new(&engine, module)
            .map_err(|error| SandboxError {
                reason: reason(&error),
            })
            .map(|module| {
                let asks = |modules: &[&str]| {
                    let mut imports = module.imports();
                    imports.any(|import| modules.contains(&import.module()))
                };
                PreparedModule {
                    asks: GROUPS.map(asks),
                    wanted: wanted(&module).into(),
                    engine,
                    module,
                }
            })
    }

    fn run(
        &self,
        module: &Self::Module,
        call: &Call,
        access: &Access,
        surroundings: &mut impl Surroundings,
    ) -> Invocation {
        let time = call.time.min(self.limits.time);
        let clock = surroundings.clock().min(self.limits.clock);
        let began = Instant::now();
        let place = match self.places.within(began, clock) {
            Ok(place) => place,
            Err(ending) => {
                let clock = began.elapsed();
                return Invocation {
                    spent: Spent {
                        clock,
                        ..Spent::default()
                    },
                    ..Invocation::ended(ending)
                };
            }
        };
        let clock = Clock::new(began, time, clock);
        let budget = call.work.min(self.limits.work);
        let mut run = Run {
            store: Store::new(
                &module.engine,
                Host::new(self.limits, (call, access), surroundings, clock),
            ),
            portion: portion(&self.limits, budget),
            budget,
            rest: budget,
            place,
        };
        let ending = run.play(module, call, access);
        let work = run.work();
        let host = run.store.into_data();
        Invocation {
            ending,
            work,
            spent: host.clock.spent(),
            lines: host.lines,
            lines_left_out: host.lines_left_out,
            denied: host.denied,
            out_of_phase: host.out_of_phase,
            refused: host.refused,
            not_emitted: host.not_emitted,
            not_called: host.not_called,
            answer: host.answer,
            reply: host.reply,
        }
    }
}

/// The work between two looks at the clock of a call that may do `budget`: as large a part of the whole
/// portion as this is of the whole work, and at least one unit.
fn portion(limits: &InvocationLimits, budget: u64) -> u64 {
    let part = u128::from(limits.portion) * u128::from(budget) / u128::from(limits.work.max(1));
    u64::try_from(part).unwrap_or(u64::MAX).max(1)
}

/// The stacks that an extension keeps for its next invocations.
const STACKS: usize = 4;

/// How the engine works. It knows nothing that the check of packages refuses. It looks at a function
/// only when that is called first, and one that it does not accept is a fault then.
fn config(limits: &InvocationLimits) -> Config {
    let mut config = Config::default();
    config
        .compilation_mode(CompilationMode::Lazy)
        .consume_fuel(true)
        .operator_cost(OperatorCost {
            memory_grow: GROW,
            table_grow: GROW,
            ..OperatorCost::default()
        })
        // What the first call translates is not counted, so that each call does the same work.
        .fuel_cost(CustomFuelCosts {
            bytes_copied_per_fuel: 32,
            fuel_per_bytes_translated: 0,
            fuel_per_bytes_validated: 0,
        })
        .set_max_recursion_depth(limits.depth)
        .set_max_stack_height(limits.stack)
        // Invocations at the same moment would otherwise wait for each other to make stacks.
        .set_max_cached_stacks(STACKS)
        .ignore_custom_sections(true)
        .allow_start_fn(false)
        .wasm_tail_call(false)
        .wasm_multi_memory(false)
        .wasm_extended_const(false)
        .wasm_memory64(false)
        .wasm_custom_page_sizes(false)
        .wasm_wide_arithmetic(false);
    config
}

/// How a call that came to its end ended, with a `debt` of work and this `rest` of what it may do.
const fn finished(debt: u64, rest: u64) -> Ending {
    if debt > rest {
        Ending::OutOfWork
    } else {
        Ending::Completed
    }
}

/// One invocation.
struct Run<'a, S> {
    store: Store<Host<'a, S>>,
    /// The work between two looks at the clock.
    portion: u64,
    /// The work that the call may do.
    budget: u64,
    /// The work that the store has not got yet.
    rest: u64,
    /// Its place among the invocations that run.
    place: Held<'a>,
}

/// Offers functions of the host to a module.
type Offer<'a, S> = fn(&mut Offered<'_, Host<'a, S>>, &Access);

impl<'a, S: Surroundings> Run<'a, S> {
    /// Makes an instance of `module` and calls the entry point of `call`, if it has that.
    fn play(&mut self, module: &PreparedModule, call: &Call, access: &Access) -> Ending {
        self.store.limiter(|host| host);
        let mut offered = Offered::new(&mut self.store, &module.wanted);
        link(&mut offered, access);
        let [
            themed,
            looks,
            proposes,
            emits,
            answers,
            calls,
            reads,
            decides,
        ] = module.asks;
        let more: [(bool, Offer<'a, S>); 8] = [
            (themed, crate::theme::link),
            (looks, crate::content::link),
            (proposes, crate::proposals::link),
            (emits, crate::events::link),
            (answers, crate::endpoint::link),
            (calls, crate::services::link),
            (reads, crate::settings::link),
            (decides, crate::sitemap::link),
        ];
        for (_, link) in more.into_iter().filter(|(asks, _)| *asks) {
            link(&mut offered, access);
        }
        // This cannot be interrupted, nor does the engine count it. Nothing of the module runs, and
        // no more data is copied than the module has.
        let instance = match offered.instantiate(&module.module) {
            Ok(instance) => instance,
            Err(error) => return ending(&error),
        };
        let set_up = self.store.data().set_up();
        if set_up > self.rest {
            return Ending::OutOfWork;
        }
        self.rest -= set_up;
        let Some(function) = instance.get_func(&self.store, call.entry.export()) else {
            return Ending::Completed;
        };
        let first = self.portion.min(self.rest);
        self.rest -= first;
        self.give(first);
        match call.arguments() {
            Some(arguments) => self.call(function, arguments),
            None => self.call(function, ()),
        }
    }

    /// Calls `function` with `arguments`, and lets it work in portions until it ends or may not go
    /// on.
    fn call<P: WasmParams>(&mut self, function: Func, arguments: P) -> Ending {
        let function = function.typed::<P, ()>(&self.store);
        let call = function.and_then(|one| one.call_resumable(&mut self.store, arguments));
        self.go_on(call)
    }

    /// Lets `call` work until it ends or may not go on.
    fn go_on(&mut self, mut call: Result<TypedResumableCall<()>, Error>) -> Ending {
        loop {
            let paused = match call {
                Ok(TypedResumableCall::OutOfFuel(paused)) => paused,
                Ok(TypedResumableCall::Finished(())) => {
                    return finished(self.store.data().debt, self.rest);
                }
                Ok(TypedResumableCall::HostTrap(stopped)) if self.store.data().waits => {
                    if !self.wait() {
                        return Ending::Busy;
                    }
                    // It goes on as if the call to the host had given this.
                    call = stopped.resume(&mut self.store, &[Val::I32(TAKEN)]);
                    continue;
                }
                Ok(TypedResumableCall::HostTrap(trap)) => {
                    return trapped(self.store.data().over.clone(), trap.host_error());
                }
                Err(error) => return ending(&error),
            };
            let left = self.left();
            let debt = self.store.data().debt;
            let missing = (paused.required_fuel() + debt).saturating_sub(left);
            if missing > self.rest {
                return Ending::OutOfWork;
            }
            if let Some(ending) = self.store.data().clock.over_soon() {
                return ending;
            }
            let more = missing.max(self.portion).min(self.rest);
            self.rest -= more;
            self.store.data_mut().debt = 0;
            self.give(left + more - debt);
            call = paused.resume(&mut self.store);
        }
    }

    /// Waits for a service without a place, and lets the time stand still meanwhile. Gives whether it has
    /// a place again.
    fn wait(&mut self) -> bool {
        let host = self.store.data_mut();
        host.waits = false;
        let (surroundings, place) = (&mut *host.surroundings, &mut self.place);
        host.clock.stand_still(|| surroundings.waited(place))
    }

    /// The work that the instance can do before it is paused.
    fn left(&self) -> u64 {
        // It fails only in an engine that counts no work.
        self.store.get_fuel().unwrap_or(0)
    }

    /// Lets the instance do `work` before it is paused.
    fn give(&mut self, work: u64) {
        // As above.
        let _ = self.store.set_fuel(work);
    }

    /// The work that was done.
    fn work(&self) -> u64 {
        let used = self.budget - self.rest - self.left() + self.store.data().debt;
        used.min(self.budget)
    }
}

/// How a call ended that a function of the host stopped with `error`, as its time was `over` or otherwise.
fn trapped(over: Option<Ending>, error: &Error) -> Ending {
    over.unwrap_or_else(|| ending(error))
}

/// How an invocation ended that `error` ended. Work that is used up is no error: the engine pauses.
fn ending(error: &Error) -> Ending {
    Ending::Fault {
        reason: reason(error),
    }
}

/// What `error` says, on one line.
fn reason(error: &Error) -> String {
    let text = error.to_string();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
