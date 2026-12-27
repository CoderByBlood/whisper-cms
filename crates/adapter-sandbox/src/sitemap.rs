//! What an extension calls to decide what the sitemap has: `whispercms:sitemap`
//! (specs/038-sitemaps-discovery contracts/host-interface.md).

use application::extensions::Surroundings;
use domain::discovery::Answered;
use domain::extension::{Access, Capability, HostCall};
use wasmi::{Caller, Error};

use crate::host::{Host, TAKEN, bytes, charge, memory, refusal};
use crate::offer::Offered;

/// The module of the function here.
pub const MODULES: [&str; 1] = [SITEMAP];
const SITEMAP: &str = "whispercms:sitemap";

/// Offers the function to a module as `access` has its capability, granted or denied.
pub fn link<S: Surroundings>(offered: &mut Offered<'_, Host<'_, S>>, access: &Access) {
    let capability = Capability::GuideCrawlers;
    let granted = access.granted().contains(&capability);
    if granted || access.denied().contains(&capability) {
        let function =
            move |mut caller: Caller<'_, Host<'_, S>>, address: u32, length: u32| match refusal(
                &mut caller,
                HostCall::SitemapAnswer,
                &[(capability, granted)],
            ) {
                Some(refused) => Ok(refused),
                None => answer(caller, address, length),
            };
        offered.add(SITEMAP, "answer", function);
    }
}

/// `whispercms:sitemap.answer`. It is given once, so that nobody has to know which one counts.
fn answer<S>(mut caller: Caller<'_, Host<'_, S>>, address: u32, length: u32) -> Result<i32, Error> {
    // One byte more than an answer may have, which tells that it is too large.
    let kept = (length as usize).min(Answered::BYTES + 1);
    charge(&mut caller, kept);
    let memory = memory(&mut caller)?;
    let (all, host) = memory.data_and_store_mut(&mut caller);
    let answer = bytes(all, address, length)?;
    let answer = answer.iter().take(kept).copied().collect();
    match host.answer.replace(answer) {
        None => Ok(TAKEN),
        Some(_) => Err(Error::new("it answered twice about the sitemap")),
    }
}
