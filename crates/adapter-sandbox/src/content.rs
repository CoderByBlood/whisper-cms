//! How themes and plugins look for published content: `whispercms:content`
//! (specs/025-theme-runtime contracts/host-interface.md, specs/038-sitemaps-discovery research R6).

use application::extensions::{LookupRefusal, Surroundings};
use domain::extension::{Access, Capability, HostCall};
use domain::theme::LookupLimits;
use wasmi::{Caller, Error};

use crate::host::{Host, bytes, charge, copy, in_time, memory, refusal};
use crate::offer::Offered;

/// The module of the functions here.
pub const MODULES: [&str; 1] = [CONTENT];
const CONTENT: &str = "whispercms:content";

/// The answers of the functions here besides those of [`refusal`].
const NONE: i32 = -3;
/// The site has no search.
const NO_SEARCH: i32 = -4;
/// Too many others are searching.
const BUSY: i32 = -5;

/// The work of a lookup, besides that of any call, in bytes as [`charge`] counts them.
const LOOKUP: usize = 10_000 * 32;

/// Offers the functions to a module, as `access` has the capability, granted or denied.
pub fn link<S: Surroundings>(offered: &mut Offered<'_, Host<'_, S>>, access: &Access) {
    // They are closures, as a function's type would name `S`, which borrows.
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
    in_time(host, given)
}
