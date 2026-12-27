//! What an instance can reach: the functions of the host interface, and the limits of its memory
//! and tables (specs/021-extension-sandbox-host/contracts/host-interface.md).
//!
//! Everything that comes from an extension is checked here, and copied.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::sync::Arc;

use application::extensions::{Call, LineLevel, LogLine, Occurrence, Reply, Surroundings};
use domain::extension::{Access, Capability, Ending, HostCall, HostInterface, InvocationLimits};
use domain::plugin_event::EmitRefusal;
use domain::proposal::ProposalRefusal;
use domain::service::CallRefusal;
use domain::setting::Settings;
use wasmi::errors::LimiterError;
use wasmi::{Caller, Error, Extern, Memory, ResourceLimiter};

use crate::clock::Clock;
use crate::offer::Offered;

/// The answers of functions of the host.
const DONE: i32 = 0;
const DENIED: i32 = 1;
const LEFT_OUT: i32 = 2;
pub const OUT_OF_PHASE: i32 = -1;
const NOT_GRANTED: i32 = -2;
/// A proposal or an event is taken.
pub const TAKEN: i32 = 0;

/// A text at an address that is not within the memory.
const OUTSIDE: &str = "it gave the host an address outside its memory";
const NO_TEXT: &str = "it gave the host a text that is not UTF-8";
const NO_MEMORY: &str = "it has no memory that the host can use";

/// The work of a call to the host, and how many bytes that it handles are one unit more.
const CALL: u64 = 100;
const BYTES: usize = 32;

/// What the host keeps about one invocation.
pub struct Host<'a, S> {
    limits: InvocationLimits,
    /// What is handled or answered.
    pub call: &'a Call,
    /// The settings of the extension, if it may read them.
    pub settings: Option<&'a Settings>,
    /// What the extension can ask.
    pub surroundings: &'a mut S,
    /// The answer to its last lookup.
    pub given: String,
    /// The address of the last asset that it asked for.
    pub asset: String,
    /// What it answered last.
    pub answer: Option<Vec<u8>>,
    /// What it answered last at an endpoint.
    pub reply: Option<Reply>,
    /// Its time.
    pub clock: Clock,
    /// How it ends, if its time was over after a call to the host that takes long.
    pub over: Option<Ending>,
    /// Whether it is stopped, as it waits for a service.
    pub waits: bool,
    /// The memory that the module exports, once the host has looked for it: it stays the same.
    exported: Option<Memory>,
    memory: usize,
    table_entries: usize,
    /// Work of the host that the present portion did not cover.
    pub debt: u64,
    /// The lines written.
    pub lines: Vec<LogLine>,
    /// How many lines are over the limit.
    pub lines_left_out: u64,
    /// How often each capability was denied.
    pub denied: BTreeMap<Capability, u64>,
    /// How often each call was made where it is not allowed.
    pub out_of_phase: BTreeMap<HostCall, u64>,
    /// How often a proposal was refused for each reason.
    pub refused: BTreeMap<ProposalRefusal, u64>,
    /// How often an event that it emitted was refused for each reason.
    pub not_emitted: BTreeMap<EmitRefusal, u64>,
    /// How often a call to a service was refused for each reason.
    pub not_called: BTreeMap<CallRefusal, u64>,
}

impl<'a, S> Host<'a, S> {
    /// That of an invocation of `call` with `access` within `limits` and the time of `clock`, in `surroundings`.
    pub fn new(
        limits: InvocationLimits,
        (call, access): (&'a Call, &'a Access),
        surroundings: &'a mut S,
        clock: Clock,
    ) -> Self {
        Self {
            limits,
            call,
            settings: access.settings().map(Arc::as_ref),
            surroundings,
            given: String::new(),
            asset: String::new(),
            answer: None,
            reply: None,
            clock,
            over: None,
            waits: false,
            exported: None,
            memory: 0,
            table_entries: 0,
            debt: 0,
            lines: Vec::new(),
            lines_left_out: 0,
            denied: BTreeMap::new(),
            out_of_phase: BTreeMap::new(),
            refused: BTreeMap::new(),
            not_emitted: BTreeMap::new(),
            not_called: BTreeMap::new(),
        }
    }

    /// The work of making the memory and the tables that the instance has now: as much as that of
    /// filling them.
    pub fn set_up(&self) -> u64 {
        units(self.memory + self.table_entries * size_of::<u64>())
    }

    /// Keeps the line of `bytes`, of which the extension wrote `length`, unless there are enough.
    fn write(&mut self, level: LineLevel, bytes: &[u8], length: usize) -> Result<i32, Error> {
        let text = match std::str::from_utf8(bytes) {
            Ok(text) => text,
            // The limit cut a character in two.
            Err(error) if error.error_len().is_none() && bytes.len() < length => {
                let whole = bytes.get(..error.valid_up_to()).unwrap_or_default();
                std::str::from_utf8(whole).unwrap_or_default()
            }
            Err(_) => return Err(Error::new(NO_TEXT)),
        };
        if self.lines.len() >= self.limits.lines {
            self.lines_left_out += 1;
            return Ok(LEFT_OUT);
        }
        self.lines.push(LogLine {
            level,
            text: text.to_owned(),
        });
        Ok(DONE)
    }
}

impl<S> ResourceLimiter for Host<'_, S> {
    fn memory_growing(
        &mut self,
        _: usize,
        desired: usize,
        _: Option<usize>,
    ) -> Result<bool, LimiterError> {
        let fits = desired <= self.limits.memory;
        if fits {
            self.memory = desired;
        }
        Ok(fits)
    }

    fn table_growing(
        &mut self,
        current: usize,
        desired: usize,
        maximum: Option<usize>,
    ) -> Result<bool, LimiterError> {
        let all = self
            .table_entries
            .saturating_add(desired.saturating_sub(current));
        let fits = all <= self.limits.table_entries && maximum.is_none_or(|most| desired <= most);
        if fits {
            self.table_entries = all;
        }
        Ok(fits)
    }

    fn instances(&self) -> usize {
        1
    }

    fn tables(&self) -> usize {
        self.limits.tables
    }

    fn memories(&self) -> usize {
        1
    }
}

/// Offers the functions of every capability of `access` to a module, and those that need none:
/// those that are denied are there and say so. Any other is missing, so that a module that imports
/// it has no instance. In this version a call to `write` is allowed in every phase in which a module
/// runs.
pub fn link<S: Surroundings>(offered: &mut Offered<'_, Host<'_, S>>, access: &Access) {
    let read = |mut caller: Caller<'_, Host<'_, S>>, address: u32, capacity: u32| {
        if !allowed(&mut caller, HostCall::EventsRead) {
            return Ok(OUT_OF_PHASE);
        }
        copy(caller, 0, address, capacity, |host| {
            let event = host.call.event.as_ref();
            event.map_or("", Occurrence::data).as_bytes()
        })
    };
    offered.add("whispercms:events", "read", read);
    let log = Capability::Log;
    let granted = access.granted().contains(&log);
    if granted || access.denied().contains(&log) {
        let write =
            move |mut caller: Caller<'_, Host<'_, S>>, level: i32, address: u32, length: u32| {
                if granted {
                    write_line(caller, level, address, length)
                } else {
                    deny(&mut caller, log);
                    Ok(DENIED)
                }
            };
        // The capability has a module.
        let module = log.import_module().unwrap_or_default();
        offered.add(module, "write", write);
    }
}

/// The work of handling `bytes` bytes.
fn units(bytes: usize) -> u64 {
    u64::try_from(bytes.div_ceil(BYTES)).unwrap_or(u64::MAX)
}

/// Denies `capability`, and counts that.
pub fn deny<S>(caller: &mut Caller<'_, Host<'_, S>>, capability: Capability) {
    charge(caller, 0);
    *caller.data_mut().denied.entry(capability).or_default() += 1;
}

/// `whispercms:log.write`.
fn write_line<S>(
    mut caller: Caller<'_, Host<'_, S>>,
    level: i32,
    address: u32,
    length: u32,
) -> Result<i32, Error> {
    let read = (length as usize).min(caller.data().limits.line);
    charge(&mut caller, read);
    let level = match level {
        0 => LineLevel::Debug,
        1 => LineLevel::Info,
        2 => LineLevel::Warning,
        3 => LineLevel::Error,
        _ => {
            return Err(Error::new(
                "it gave the host a level of a line that there is none of",
            ));
        }
    };
    let memory = memory(&mut caller)?;
    let (all, host) = memory.data_and_store_mut(&mut caller);
    let line = bytes(all, address, length)?;
    let text = line.get(..read).unwrap_or_default();
    host.write(level, text, line.len())
}

/// Whether what is handled allows `call`. If not, that is counted, and `call` is to give
/// [`OUT_OF_PHASE`].
pub fn allowed<S>(caller: &mut Caller<'_, Host<'_, S>>, call: HostCall) -> bool {
    let allowed = caller.data().call.allows(call);
    if !allowed {
        charge(caller, 0);
        *caller.data_mut().out_of_phase.entry(call).or_default() += 1;
    }
    allowed
}

/// What `call` gives if the phase does not allow it, or if one of the capabilities that it `needs` is
/// not granted.
pub fn refusal<S>(
    caller: &mut Caller<'_, Host<'_, S>>,
    call: HostCall,
    needs: &[(Capability, bool)],
) -> Option<i32> {
    if !allowed(caller, call) {
        return Some(OUT_OF_PHASE);
    }
    let missing = needs.iter().find(|(_, granted)| !granted);
    missing.map(|(capability, _)| {
        deny(caller, *capability);
        NOT_GRANTED
    })
}

/// The `length` bytes of text at `address`, for which the call is charged, and the host. Of more than
/// `most` it gives one byte more, which tells that they are too many; whatever they say, that is
/// refused.
pub fn written<'c, 'a, S>(
    caller: &'c mut Caller<'_, Host<'a, S>>,
    address: u32,
    length: u32,
    most: usize,
) -> Result<(&'c [u8], &'c mut Host<'a, S>), Error> {
    let kept = (length as usize).min(most + 1);
    charge(caller, kept);
    let memory = memory(caller)?;
    let (all, host) = memory.data_and_store_mut(caller);
    let all = bytes(all, address, length)?;
    let read = all.get(..kept).unwrap_or_default();
    if read.len() == all.len() {
        text(read)?;
    }
    Ok((read, host))
}

/// `given`, unless the time was over when the host had done what is not interrupted.
pub fn in_time<S>(host: &mut Host<'_, S>, given: i32) -> Result<i32, Error> {
    host.over = host.clock.over();
    host.over
        .is_none()
        .then_some(given)
        .ok_or_else(|| Error::new("its time was over after a call to the host"))
}

/// Copies the bytes that `found` finds to `address` if the `capacity` there is enough, and gives its
/// length either way. The call is charged for `read` bytes besides those that it copies.
pub fn copy<S>(
    mut caller: Caller<'_, Host<'_, S>>,
    read: usize,
    address: u32,
    capacity: u32,
    found: impl for<'h> Fn(&'h Host<'_, S>) -> &'h [u8],
) -> Result<i32, Error> {
    let length = found(caller.data()).len();
    charge(&mut caller, read + copied(length, capacity));
    let memory = memory(&mut caller)?;
    let (all, host) = memory.data_and_store_mut(&mut caller);
    put(all, address, capacity, found(host))
}

/// How many of `length` bytes are copied to where there is room for `capacity`: all or none.
pub const fn copied(length: usize, capacity: u32) -> usize {
    if capacity as usize >= length {
        length
    } else {
        0
    }
}

/// Copies `found` to `address` of `memory` if the `capacity` there is enough, and gives its length either way.
pub fn put(memory: &mut [u8], address: u32, capacity: u32, found: &[u8]) -> Result<i32, Error> {
    let mut room = memory
        .get_mut(address as usize..)
        .and_then(|bytes| bytes.get_mut(..capacity as usize))
        .ok_or_else(|| Error::new(OUTSIDE))?;
    let copied = found.get(..copied(found.len(), capacity));
    // There is room for all of it, and writing to memory does not fail.
    let _ = room.write(copied.unwrap_or_default());
    Ok(i32::try_from(found.len()).unwrap_or(i32::MAX))
}

/// The memory that the module exports.
pub fn memory<S>(caller: &mut Caller<'_, Host<'_, S>>) -> Result<Memory, Error> {
    if let Some(memory) = caller.data().exported {
        return Ok(memory);
    }
    let memory = caller
        .get_export(HostInterface::MEMORY)
        .and_then(Extern::into_memory)
        .ok_or_else(|| Error::new(NO_MEMORY))?;
    caller.data_mut().exported = Some(memory);
    Ok(memory)
}

/// The `length` bytes at `address` of `memory`.
pub fn bytes(memory: &[u8], address: u32, length: u32) -> Result<&[u8], Error> {
    memory
        .get(address as usize..)
        .and_then(|bytes| bytes.get(..length as usize))
        .ok_or_else(|| Error::new(OUTSIDE))
}

/// `bytes` as text.
pub fn text(bytes: &[u8]) -> Result<&str, Error> {
    std::str::from_utf8(bytes).map_err(|_| Error::new(NO_TEXT))
}

/// Counts a call to the host that reads `bytes` bytes as work of the extension. What the present
/// portion does not cover is a debt, which the next one pays.
pub fn charge<S>(caller: &mut Caller<'_, Host<'_, S>>, bytes: usize) {
    work(caller, CALL + units(bytes));
}

/// Counts `cost` units as work of the extension, as [`charge`] does.
pub fn work<S>(caller: &mut Caller<'_, Host<'_, S>>, cost: u64) {
    // Both fail only in an engine that counts no work.
    let left = caller.get_fuel().unwrap_or(0);
    let _ = caller.set_fuel(left.saturating_sub(cost));
    caller.data_mut().debt += cost.saturating_sub(left);
}
