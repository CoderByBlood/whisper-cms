//! Running modules: the engine, and the work and time that an invocation gets
//! (specs/021-extension-sandbox-host/research.md R1 to R5).

use std::fmt;
use std::time::Instant;

use application::extensions::{Call, Invocation, Sandbox, SandboxError, Surroundings};
use domain::extension::{Access, Ending, InvocationLimits};
use wasmi::{
    CompilationMode, Config, CustomFuelCosts, Engine, Error, Func, Linker, Module, OperatorCost,
    Store, TypedResumableCall, WasmParams,
};

use crate::host::{Host, link};
use crate::places::Places;

/// The work of growing a memory or a table, which takes far longer than other instructions.
const GROW: u8 = 100;

/// Runs modules with `wasmi`.
#[derive(Debug)]
pub struct WasmSandbox {
    limits: InvocationLimits,
    places: Places,
}

impl Default for WasmSandbox {
    /// A sandbox with the limits of servers.
    fn default() -> Self {
        Self::new(InvocationLimits::STANDARD)
    }
}

impl WasmSandbox {
    /// A sandbox with `limits`.
    #[must_use]
    pub const fn new(limits: InvocationLimits) -> Self {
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
    /// Whether it asks for the functions of each of [`GROUPS`], which cost every invocation if they are
    /// offered.
    asks: [bool; 4],
}

/// The modules of functions that are only offered to a module that asks for them: those of themes, those
/// that propose, that which emits, and those of endpoints. [`Run::play`] offers them in this order.
const GROUPS: [&[&str]; 4] = [
    &crate::theme::MODULES,
    &crate::proposals::MODULES,
    &crate::events::MODULES,
    &crate::endpoint::MODULES,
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
        let began = Instant::now();
        let deadline = began + time;
        let Some(_place) = self.places.take(deadline) else {
            return Invocation::ended(Ending::Busy);
        };
        let budget = call.work.min(self.limits.work);
        let mut run = Run {
            store: Store::new(
                &module.engine,
                Host::new(self.limits, call, surroundings, deadline),
            ),
            portion: portion(&self.limits, budget),
            budget,
            rest: budget,
            last_look: began + time.saturating_sub(time / RESERVE),
        };
        let ending = run.play(module, call, access);
        let work = run.work();
        let host = run.store.into_data();
        Invocation {
            ending,
            work,
            lines: host.lines,
            lines_left_out: host.lines_left_out,
            denied: host.denied,
            out_of_phase: host.out_of_phase,
            refused: host.refused,
            not_emitted: host.not_emitted,
            answer: host.answer,
            reply: host.reply,
        }
    }
}

/// The part of its time that a call does not begin another portion in, as one over this: what it began
/// before then ends in time, also on a machine that takes several times as long as others.
const RESERVE: u32 = 20;

/// The work between two looks at the clock of a call that may do `budget`: as large a part of the whole
/// portion as this is of the whole work, and at least one unit.
fn portion(limits: &InvocationLimits, budget: u64) -> u64 {
    let part = u128::from(limits.portion) * u128::from(budget) / u128::from(limits.work.max(1));
    u64::try_from(part).unwrap_or(u64::MAX).max(1)
}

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
        .set_max_cached_stacks(1)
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

/// One invocation.
struct Run<'a, S> {
    store: Store<Host<'a, S>>,
    /// The work between two looks at the clock.
    portion: u64,
    /// The work that the call may do.
    budget: u64,
    /// The work that the store has not got yet.
    rest: u64,
    /// When it gets no more work, although some is left.
    last_look: Instant,
}

/// Offers functions of the host to a module.
type Offer<'a, S> = fn(&mut Linker<Host<'a, S>>, &Access);

impl<'a, S: Surroundings> Run<'a, S> {
    /// Makes an instance of `module` and calls the entry point of `call`, if it has that.
    fn play(&mut self, module: &PreparedModule, call: &Call, access: &Access) -> Ending {
        self.store.limiter(|host| host);
        let mut linker = Linker::new(&module.engine);
        link(&mut linker, access);
        let [themed, proposes, emits, answers] = module.asks;
        let more: [(bool, Offer<'a, S>); 4] = [
            (themed, crate::theme::link),
            (proposes, crate::proposals::link),
            (emits, crate::events::link),
            (answers, crate::endpoint::link),
        ];
        for (_, link) in more.into_iter().filter(|(asks, _)| *asks) {
            link(&mut linker, access);
        }
        // This cannot be interrupted, nor does the engine count it. Nothing of the module runs, and
        // no more data is copied than the module has.
        let instance = match linker.instantiate_and_start(&mut self.store, &module.module) {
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
        let function = match function.typed::<P, ()>(&self.store) {
            Ok(function) => function,
            Err(error) => return ending(&error),
        };
        let mut call = function.call_resumable(&mut self.store, arguments);
        loop {
            let paused = match call {
                Ok(TypedResumableCall::OutOfFuel(paused)) => paused,
                Ok(TypedResumableCall::Finished(())) => {
                    return if self.store.data().debt > self.rest {
                        Ending::OutOfWork
                    } else {
                        Ending::Completed
                    };
                }
                Ok(TypedResumableCall::HostTrap(trap)) => {
                    return trapped(self.store.data().late, trap.host_error());
                }
                Err(error) => return ending(&error),
            };
            let left = self.left();
            let debt = self.store.data().debt;
            let missing = (paused.required_fuel() + debt).saturating_sub(left);
            if missing > self.rest {
                return Ending::OutOfWork;
            }
            if Instant::now() >= self.last_look {
                return Ending::OutOfTime;
            }
            let more = missing.max(self.portion).min(self.rest);
            self.rest -= more;
            self.store.data_mut().debt = 0;
            self.give(left + more - debt);
            call = paused.resume(&mut self.store);
        }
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

/// How a call ended that a function of the host stopped with `error`, as it was `late` or otherwise.
fn trapped(late: bool, error: &Error) -> Ending {
    if late {
        Ending::OutOfTime
    } else {
        ending(error)
    }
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
