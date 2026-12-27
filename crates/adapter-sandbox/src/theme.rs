//! What a theme's handler calls: `whispercms:theme`
//! (specs/025-theme-runtime contracts/host-interface.md).

use application::extensions::{RouteCall, Surroundings};
use domain::extension::{Access, HostCall};
use domain::theme::AnswerLimits;
use wasmi::{Caller, Error};

use crate::host::{Host, OUT_OF_PHASE, allowed, bytes, charge, copy, memory, text};
use crate::offer::Offered;

/// The module of the functions here.
pub const MODULES: [&str; 1] = [THEME];
const THEME: &str = "whispercms:theme";

/// The answers of the functions here besides [`OUT_OF_PHASE`].
const DONE: i32 = 0;
const NONE: i32 = -3;

/// Offers the functions to a module.
pub fn link<S: Surroundings>(offered: &mut Offered<'_, Host<'_, S>>, _: &Access) {
    // Each fails only for a name that is there already. They are closures, as a function's type
    // would name `S`, which borrows.
    let request = |caller: Caller<'_, Host<'_, S>>, address: u32, capacity: u32| {
        routed(caller, HostCall::ThemeRequest, address, capacity, |route| {
            &route.request
        })
    };
    let found = |caller: Caller<'_, Host<'_, S>>, address: u32, capacity: u32| {
        routed(caller, HostCall::ThemeFound, address, capacity, |route| {
            &route.found
        })
    };
    let asset =
        |mut caller: Caller<'_, Host<'_, S>>, name: u32, length: u32, to: u32, capacity: u32| {
            if allowed(&mut caller, HostCall::ThemeAsset) {
                asset(caller, name, length, to, capacity)
            } else {
                Ok(OUT_OF_PHASE)
            }
        };
    let answer = |mut caller: Caller<'_, Host<'_, S>>, address: u32, length: u32| {
        if allowed(&mut caller, HostCall::ThemeAnswer) {
            answer(caller, address, length)
        } else {
            Ok(OUT_OF_PHASE)
        }
    };
    offered.add(THEME, "request", request);
    offered.add(THEME, "found", found);
    offered.add(THEME, "asset", asset);
    offered.add(THEME, "answer", answer);
}

/// `whispercms:theme.request` and `found`: the text of the request that `text` finds.
fn routed<S>(
    mut caller: Caller<'_, Host<'_, S>>,
    call: HostCall,
    address: u32,
    capacity: u32,
    text: impl for<'r> Fn(&'r RouteCall) -> &'r str,
) -> Result<i32, Error> {
    if !allowed(&mut caller, call) {
        return Ok(OUT_OF_PHASE);
    }
    copy(caller, 0, address, capacity, |host| {
        host.call.route.as_ref().map_or("", &text).as_bytes()
    })
}

/// `whispercms:theme.asset`.
fn asset<S: Surroundings>(
    mut caller: Caller<'_, Host<'_, S>>,
    name: u32,
    length: u32,
    address: u32,
    capacity: u32,
) -> Result<i32, Error> {
    let memory = memory(&mut caller)?;
    let name = bytes(memory.data(&caller), name, length)?;
    let name = text(name)?;
    let found = caller.data().surroundings.asset(name).map(str::to_owned);
    let Some(found) = found else {
        charge(&mut caller, length as usize);
        return Ok(NONE);
    };
    caller.data_mut().asset = found;
    copy(caller, length as usize, address, capacity, |host| {
        host.asset.as_bytes()
    })
}

/// `whispercms:theme.answer`.
fn answer<S>(mut caller: Caller<'_, Host<'_, S>>, address: u32, length: u32) -> Result<i32, Error> {
    // One byte more than an answer may have, which tells that it is too large.
    let kept = (length as usize).min(AnswerLimits::BYTES + 1);
    charge(&mut caller, kept);
    let memory = memory(&mut caller)?;
    let (all, host) = memory.data_and_store_mut(&mut caller);
    let answer = bytes(all, address, length)?;
    host.answer = Some(answer.iter().take(kept).copied().collect());
    Ok(DONE)
}
