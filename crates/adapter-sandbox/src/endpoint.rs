//! What the handler of a plugin's endpoint calls: `whispercms:endpoint` (specs/027-plugin-endpoints
//! contracts/host-interface.md).

use application::extensions::{Reply, Surroundings};
use domain::extension::{Access, Capability, HostCall};
use wasmi::{Caller, Error, Linker};

use crate::host::{Host, TAKEN, bytes, charge, copy, memory, refusal};

/// The module of the functions here.
pub const MODULES: [&str; 1] = [ENDPOINT];
const ENDPOINT: &str = "whispercms:endpoint";

/// Offers the functions to a module as `access` has their capability, granted or denied.
pub fn link<S: Surroundings>(linker: &mut Linker<Host<'_, S>>, access: &Access) {
    let capability = Capability::ServeEndpoints;
    let granted = access.granted().contains(&capability);
    if granted || access.denied().contains(&capability) {
        offer(linker, [(capability, granted)]);
    }
}

/// Offers the functions, which need `needs`.
fn offer<S: Surroundings>(linker: &mut Linker<Host<'_, S>>, needs: [(Capability, bool); 1]) {
    let request =
        move |mut caller: Caller<'_, Host<'_, S>>, address: u32, capacity: u32| match refusal(
            &mut caller,
            HostCall::EndpointRequest,
            &needs,
        ) {
            Some(refused) => Ok(refused),
            None => copy(caller, 0, address, capacity, |host| {
                let call = host.call.endpoint.as_ref();
                call.map_or("", |call| &call.request).as_bytes()
            }),
        };
    let message =
        move |mut caller: Caller<'_, Host<'_, S>>, address: u32, capacity: u32| match refusal(
            &mut caller,
            HostCall::EndpointMessage,
            &needs,
        ) {
            Some(refused) => Ok(refused),
            None => copy(caller, 0, address, capacity, |host| {
                host.surroundings.message()
            }),
        };
    let answer = move |mut caller: Caller<'_, Host<'_, S>>,
                       head: u32,
                       head_length: u32,
                       content: u32,
                       length: u32| {
        match refusal(&mut caller, HostCall::EndpointAnswer, &needs) {
            Some(refused) => Ok(refused),
            None => answer(caller, [(head, head_length), (content, length)]),
        }
    };
    // Each fails only for a name that is there already.
    let _ = linker.func_wrap(ENDPOINT, "request", request);
    let _ = linker.func_wrap(ENDPOINT, "message", message);
    let _ = linker.func_wrap(ENDPOINT, "answer", answer);
}

/// `whispercms:endpoint.answer`, with the addresses and lengths of the head and the content.
fn answer<S>(mut caller: Caller<'_, Host<'_, S>>, parts: [(u32, u32); 2]) -> Result<i32, Error> {
    let [(head, head_length), (content, length)] = parts;
    let [most_head, most] = Reply::KEPT;
    let kept_head = (head_length as usize).min(most_head);
    let kept = (length as usize).min(most);
    charge(&mut caller, kept_head + kept);
    let memory = memory(&caller)?;
    let (all, host) = memory.data_and_store_mut(&mut caller);
    let head = bytes(all, head, head_length)?;
    let content = bytes(all, content, length)?;
    host.reply = Some(Reply {
        head: head.iter().take(kept_head).copied().collect(),
        content: content.iter().take(kept).copied().collect(),
    });
    Ok(TAKEN)
}
