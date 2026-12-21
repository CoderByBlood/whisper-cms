//! What an instance can reach: the functions of the host interface, and the limits of its memory
//! and tables (specs/021-extension-sandbox-host/contracts/host-interface.md).
//!
//! Everything that comes from an extension is checked here, and copied.

use std::collections::BTreeMap;

use application::extensions::{Call, LineLevel, LogLine};
use domain::extension::{Access, Capability, HostCall, HostInterface, InvocationLimits, Phase};
use wasmi::errors::LimiterError;
use wasmi::{Caller, Error, Extern, Linker, ResourceLimiter};

/// The answers of functions of the host.
const DONE: i32 = 0;
const DENIED: i32 = 1;
const LEFT_OUT: i32 = 2;
const OUT_OF_PHASE: i32 = -1;

/// The work of a call to the host, and how many bytes that it handles are one unit more.
const CALL: u64 = 100;
const BYTES: usize = 32;

/// What the host keeps about one invocation.
#[derive(Debug)]
pub struct Host {
    limits: InvocationLimits,
    phase: Phase,
    /// The data of the event that is handled, if any.
    event: Vec<u8>,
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
}

impl Host {
    /// That of an invocation of `call` within `limits`.
    pub fn new(limits: InvocationLimits, call: &Call) -> Self {
        Self {
            limits,
            phase: call.phase(),
            event: call
                .event
                .as_ref()
                .map_or_default(|event| event.data().as_bytes().to_vec()),
            memory: 0,
            table_entries: 0,
            debt: 0,
            lines: Vec::new(),
            lines_left_out: 0,
            denied: BTreeMap::new(),
            out_of_phase: BTreeMap::new(),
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
            Err(_) => return Err(Error::new("it gave the host a text that is not UTF-8")),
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

impl ResourceLimiter for Host {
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
pub fn link(linker: &mut Linker<Host>, access: &Access) {
    // It fails only for a name that is there already.
    let _ = linker.func_wrap("whispercms:events", "read", read_event);
    let log = Capability::Log;
    let granted = access.granted().contains(&log);
    if granted || access.denied().contains(&log) {
        let write = move |caller: Caller<'_, Host>, level: i32, address: u32, length: u32| {
            if granted {
                write_line(caller, level, address, length)
            } else {
                Ok(deny(caller, log))
            }
        };
        // As above. The capability has a module.
        let module = log.import_module().unwrap_or_default();
        let _ = linker.func_wrap(module, "write", write);
    }
}

/// The work of handling `bytes` bytes.
fn units(bytes: usize) -> u64 {
    u64::try_from(bytes.div_ceil(BYTES)).unwrap_or(u64::MAX)
}

/// Denies `capability`, and counts that.
fn deny(mut caller: Caller<'_, Host>, capability: Capability) -> i32 {
    charge(&mut caller, 0);
    *caller.data_mut().denied.entry(capability).or_default() += 1;
    DENIED
}

/// `whispercms:log.write`.
fn write_line(
    mut caller: Caller<'_, Host>,
    level: i32,
    address: u32,
    length: u32,
) -> Result<i32, Error> {
    let (address, length) = (address as usize, length as usize);
    let read = length.min(caller.data().limits.line);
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
    let memory = caller
        .get_export(HostInterface::MEMORY)
        .and_then(Extern::into_memory)
        .ok_or_else(|| Error::new("it has no memory that the host can read"))?;
    let (bytes, host) = memory.data_and_store_mut(&mut caller);
    let text = bytes
        .get(address..)
        .and_then(|bytes| bytes.get(..length))
        .and_then(|bytes| bytes.get(..read))
        .ok_or_else(|| Error::new("it gave the host an address outside its memory"))?;
    host.write(level, text, length)
}

/// `whispercms:events.read`.
fn read_event(mut caller: Caller<'_, Host>, address: u32, capacity: u32) -> Result<i32, Error> {
    if !caller.data().phase.allows(HostCall::EventsRead) {
        charge(&mut caller, 0);
        *caller
            .data_mut()
            .out_of_phase
            .entry(HostCall::EventsRead)
            .or_default() += 1;
        return Ok(OUT_OF_PHASE);
    }
    let (address, capacity) = (address as usize, capacity as usize);
    let length = caller.data().event.len();
    let copied = if capacity >= length { length } else { 0 };
    charge(&mut caller, copied);
    let memory = caller
        .get_export(HostInterface::MEMORY)
        .and_then(Extern::into_memory)
        .ok_or_else(|| Error::new("it has no memory that the host can write to"))?;
    let (bytes, host) = memory.data_and_store_mut(&mut caller);
    let room = bytes
        .get_mut(address..)
        .and_then(|bytes| bytes.get_mut(..capacity))
        .ok_or_else(|| Error::new("it gave the host an address outside its memory"))?;
    let event = host.event.get(..copied).unwrap_or_default();
    room.iter_mut()
        .zip(event)
        .for_each(|(to, from)| *to = *from);
    Ok(i32::try_from(length).unwrap_or(i32::MAX))
}

/// Counts a call to the host that reads `bytes` bytes as work of the extension. What the present
/// portion does not cover is a debt, which the next one pays.
fn charge(caller: &mut Caller<'_, Host>, bytes: usize) {
    let cost = CALL + units(bytes);
    // Both fail only in an engine that counts no work.
    let left = caller.get_fuel().unwrap_or(0);
    let _ = caller.set_fuel(left.saturating_sub(cost));
    caller.data_mut().debt += cost.saturating_sub(left);
}
