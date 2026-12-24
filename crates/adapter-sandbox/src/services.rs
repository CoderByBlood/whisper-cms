//! What the handler of a plugin calls to use the services of others: `whispercms:services` and
//! `whispercms:services-wait` (specs/028-outbound-network contracts/host-interface.md).

use application::extensions::Surroundings;
use domain::extension::{Access, Capability, HostCall};
use domain::service::{CallRefusal, ServiceCallLimits};
use wasmi::{Caller, Error, Linker};

use crate::host::{Host, TAKEN, bytes, charge, copy, in_time, memory, refusal};

/// The modules of the functions here.
pub const MODULES: [&str; 2] = [SERVICES, WAIT];
const SERVICES: &str = "whispercms:services";
const WAIT: &str = "whispercms:services-wait";

/// Offers the functions to a module as `access` has their capabilities, granted or denied.
pub fn link<S: Surroundings>(linker: &mut Linker<Host<'_, S>>, access: &Access) {
    let granted = |capability| {
        let granted = access.granted().contains(&capability);
        (granted || access.denied().contains(&capability)).then_some([(capability, granted)])
    };
    if let Some(needs) = granted(Capability::CallServices) {
        offer(linker, needs);
    }
    if let Some(needs) = granted(Capability::WaitForServices) {
        let wait = move |mut caller: Caller<'_, Host<'_, S>>,
                         head: u32,
                         head_length: u32,
                         message: u32,
                         length: u32| {
            match refusal(&mut caller, HostCall::ServiceWait, &needs) {
                Some(refused) => Ok(refused),
                None => wait(caller, [(head, head_length), (message, length)]),
            }
        };
        // It fails only for a name that is there already.
        let _ = linker.func_wrap(WAIT, "wait", wait);
    }
}

/// Offers the functions of `whispercms:services`, which need `needs`.
fn offer<S: Surroundings>(linker: &mut Linker<Host<'_, S>>, needs: [(Capability, bool); 1]) {
    let call = move |mut caller: Caller<'_, Host<'_, S>>,
                     head: u32,
                     head_length: u32,
                     message: u32,
                     length: u32| {
        match refusal(&mut caller, HostCall::ServiceCall, &needs) {
            Some(refused) => Ok(refused),
            None => call(caller, [(head, head_length), (message, length)]),
        }
    };
    let outcome =
        move |mut caller: Caller<'_, Host<'_, S>>, address: u32, capacity: u32| match refusal(
            &mut caller,
            HostCall::ServiceOutcome,
            &needs,
        ) {
            Some(refused) => Ok(refused),
            None => copy(caller, 0, address, capacity, |host| {
                host.surroundings.outcome().as_bytes()
            }),
        };
    let content =
        move |mut caller: Caller<'_, Host<'_, S>>, address: u32, capacity: u32| match refusal(
            &mut caller,
            HostCall::ServiceContent,
            &needs,
        ) {
            Some(refused) => Ok(refused),
            None => copy(caller, 0, address, capacity, |host| {
                host.surroundings.content()
            }),
        };
    // Each fails only for a name that is there already.
    let _ = linker.func_wrap(SERVICES, "call", call);
    let _ = linker.func_wrap(SERVICES, "outcome", outcome);
    let _ = linker.func_wrap(SERVICES, "content", content);
}

/// `whispercms:services.call`, with the addresses and lengths of the head and the message. Of one that
/// is too long, one byte more than there may be is given on, which is refused.
fn call<S: Surroundings>(
    mut caller: Caller<'_, Host<'_, S>>,
    parts: [(u32, u32); 2],
) -> Result<i32, Error> {
    let (given, host) = give(&mut caller, parts, S::call_service)?;
    in_time(host, given)
}

/// `whispercms:services-wait.wait`, with the same. If the call is taken, the instance is stopped, and
/// the engine lets it go on with [`TAKEN`] when the call ended.
fn wait<S: Surroundings>(
    mut caller: Caller<'_, Host<'_, S>>,
    parts: [(u32, u32); 2],
) -> Result<i32, Error> {
    let (given, host) = give(&mut caller, parts, S::wait_for_service)?;
    let given = in_time(host, given);
    host.waits = given.as_ref().is_ok_and(|given| *given == TAKEN);
    if host.waits {
        Err(Error::new("it waits for a service"))
    } else {
        given
    }
}

/// Gives the head and the message at `parts` to `take`, and what that says to the instance, with its
/// host.
fn give<'c, 'a, S: Surroundings>(
    caller: &'c mut Caller<'_, Host<'a, S>>,
    parts: [(u32, u32); 2],
    take: impl FnOnce(&mut S, &[u8], &[u8]) -> Result<(), CallRefusal>,
) -> Result<(i32, &'c mut Host<'a, S>), Error> {
    let [(head, head_length), (message, length)] = parts;
    let kept_head = (head_length as usize).min(ServiceCallLimits::HEAD + 1);
    let kept = (length as usize).min(ServiceCallLimits::MESSAGE + 1);
    charge(caller, kept_head + kept);
    let memory = memory(caller)?;
    let (all, host) = memory.data_and_store_mut(caller);
    let head = bytes(all, head, head_length)?;
    let message = bytes(all, message, length)?;
    let head = head.get(..kept_head).unwrap_or_default();
    let message = message.get(..kept).unwrap_or_default();
    let given = match take(host.surroundings, head, message) {
        Ok(()) => TAKEN,
        Err(refusal) => refused(host, refusal),
    };
    Ok((given, host))
}

/// Counts that a call was refused for `refusal`, and gives its code.
fn refused<S>(host: &mut Host<'_, S>, refusal: CallRefusal) -> i32 {
    *host.not_called.entry(refusal).or_default() += 1;
    refusal.code()
}
