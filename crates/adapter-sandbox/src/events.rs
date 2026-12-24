//! What the handler of a plugin calls to emit an event for other plugins: `whispercms:plugin-events`
//! (specs/081-plugin-events contracts/host-interface.md).

use application::extensions::Surroundings;
use domain::extension::{Access, Capability, HostCall};
use domain::plugin_event::EmitLimits;
use wasmi::{Caller, Error, Linker};

use crate::host::{Host, TAKEN, in_time, refusal, written};

/// The module of the function here.
pub const MODULES: [&str; 1] = [EVENTS];
const EVENTS: &str = "whispercms:plugin-events";

/// Offers the function to a module as `access` has its capability, granted or denied.
pub fn link<S: Surroundings>(linker: &mut Linker<Host<'_, S>>, access: &Access) {
    let capability = Capability::EmitEvents;
    let granted = access.granted().contains(&capability);
    if granted || access.denied().contains(&capability) {
        let function =
            move |mut caller: Caller<'_, Host<'_, S>>, address: u32, length: u32| match refusal(
                &mut caller,
                HostCall::EventsEmit,
                &[(capability, granted)],
            ) {
                Some(refused) => Ok(refused),
                None => emit(caller, address, length),
            };
        // It fails only for a name that is there already.
        let _ = linker.func_wrap(EVENTS, "emit", function);
    }
}

/// Gives the surroundings what is emitted.
fn emit<S: Surroundings>(
    mut caller: Caller<'_, Host<'_, S>>,
    address: u32,
    length: u32,
) -> Result<i32, Error> {
    let (event, host) = written(&mut caller, address, length, EmitLimits::BYTES)?;
    let given = match host.surroundings.emit(event) {
        Ok(()) => TAKEN,
        Err(refusal) => {
            *host.not_emitted.entry(refusal).or_default() += 1;
            refusal.number()
        }
    };
    in_time(host, given)
}
