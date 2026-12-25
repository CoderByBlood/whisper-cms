//! What a theme's handler calls: `whispercms:theme` and `whispercms:content`
//! (specs/025-theme-runtime contracts/host-interface.md).

use std::time::Instant;

use application::extensions::{LookupRefusal, RouteCall, Surroundings};
use domain::extension::{Access, Capability, HostCall};
use domain::theme::{AnswerLimits, LookupLimits};
use wasmi::{Caller, Error};

use crate::host::{Host, OUT_OF_PHASE, allowed, bytes, charge, copy, memory, refusal, text};
use crate::offer::Offered;

/// The modules of the functions here.
pub const MODULES: [&str; 2] = [THEME, CONTENT];
const THEME: &str = "whispercms:theme";
const CONTENT: &str = "whispercms:content";

/// The answers of the functions here besides those of [`refusal`].
const DONE: i32 = 0;
const NONE: i32 = -3;
/// The site has no search.
const NO_SEARCH: i32 = -4;
/// Too many others are searching.
const BUSY: i32 = -5;

/// The work of a lookup, besides that of any call, in bytes as [`charge`] counts them.
const LOOKUP: usize = 10_000 * 32;

/// Offers the functions to a module: those of `whispercms:content` as `access` has the capability,
/// granted or denied.
pub fn link<S: Surroundings>(offered: &mut Offered<'_, Host<'_, S>>, access: &Access) {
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
    let content = Capability::ReadContent;
    let granted = access.granted().contains(&content);
    if granted || access.denied().contains(&content) {
        let find =
            move |mut caller: Caller<'_, Host<'_, S>>, address: u32, length: u32| match refusal(
                &mut caller,
                HostCall::ContentFind,
                &[(content, granted)],
            ) {
                Some(refused) => Ok(refused),
                None => find(caller, address, length),
            };
        let read =
            move |mut caller: Caller<'_, Host<'_, S>>, address: u32, capacity: u32| match refusal(
                &mut caller,
                HostCall::ContentRead,
                &[(content, granted)],
            ) {
                Some(refused) => Ok(refused),
                None => copy(caller, 0, address, capacity, |host| host.given.as_bytes()),
            };
        offered.add(CONTENT, "find", find);
        offered.add(CONTENT, "read", read);
    }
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

/// `whispercms:content.find`. The time is looked at afterwards, as reading the index is not
/// interrupted.
fn find<S: Surroundings>(
    mut caller: Caller<'_, Host<'_, S>>,
    address: u32,
    length: u32,
) -> Result<i32, Error> {
    let read = (length as usize).min(LookupLimits::BYTES);
    charge(&mut caller, LOOKUP + read);
    let memory = memory(&mut caller)?;
    let (all, host) = memory.data_and_store_mut(&mut caller);
    let lookup = bytes(all, address, length)?;
    let given = match host.surroundings.find(lookup) {
        Ok(given) => {
            given.clone_into(&mut host.given);
            i32::try_from(given.len()).unwrap_or(i32::MAX)
        }
        Err(LookupRefusal::Enough) => NONE,
        Err(LookupRefusal::NoSearch) => NO_SEARCH,
        Err(LookupRefusal::Busy) => BUSY,
        Err(LookupRefusal::Bad(problem)) => {
            return Err(Error::new(format!(
                "it asked what cannot be asked: {problem}"
            )));
        }
    };
    host.late = Instant::now() >= host.deadline;
    (!host.late)
        .then_some(given)
        .ok_or_else(|| Error::new("its time was over after a lookup"))
}
