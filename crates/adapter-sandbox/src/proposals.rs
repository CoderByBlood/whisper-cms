//! What the handler of a plugin calls to propose: `whispercms:response` and `whispercms:script`
//! (specs/026-plugin-response-proposals contracts/host-interface.md).

use std::time::Instant;

use application::extensions::Surroundings;
use domain::extension::{Access, Capability, HostCall};
use domain::proposal::ProposalLimits;
use wasmi::{Caller, Error, Linker};

use crate::host::{Host, bytes, charge, memory, refusal, text, work};

/// The modules of the functions here.
pub const MODULES: [&str; 2] = [RESPONSE, SCRIPT];
const RESPONSE: &str = "whispercms:response";
const SCRIPT: &str = "whispercms:script";

/// The answer when a proposal is taken.
const TAKEN: i32 = 0;

/// Offers each function to a module as `access` has its capability, granted or denied. A script needs
/// the capability to propose too.
pub fn link<S: Surroundings>(linker: &mut Linker<Host<'_, S>>, access: &Access) {
    let has = |capability| (capability, access.granted().contains(&capability));
    let asked = |capability| has(capability).1 || access.denied().contains(&capability);
    let proposes = has(Capability::ProposeResponses);
    let scripts = has(Capability::AddScripts);
    // Each fails only for a name that is there already.
    if asked(Capability::ProposeResponses) {
        let response = move |mut caller: Caller<'_, Host<'_, S>>, address: u32, length: u32| {
            let call = HostCall::ResponsePropose;
            match refusal(&mut caller, call, &[proposes]) {
                Some(refused) => Ok(refused),
                None => propose(caller, call, address, length),
            }
        };
        let _ = linker.func_wrap(RESPONSE, "propose", response);
    }
    if asked(Capability::AddScripts) {
        let script = move |mut caller: Caller<'_, Host<'_, S>>, address: u32, length: u32| {
            let call = HostCall::ScriptPropose;
            match refusal(&mut caller, call, &[scripts, proposes]) {
                Some(refused) => Ok(refused),
                None => propose(caller, call, address, length),
            }
        };
        let _ = linker.func_wrap(SCRIPT, "propose", script);
    }
}

/// Gives the surroundings what is proposed. The time is looked at afterwards, as cleaning HTML is not
/// interrupted.
fn propose<S: Surroundings>(
    mut caller: Caller<'_, Host<'_, S>>,
    call: HostCall,
    address: u32,
    length: u32,
) -> Result<i32, Error> {
    // One byte more than a proposal may have, which tells that it is too large.
    let kept = (length as usize).min(ProposalLimits::BYTES + 1);
    charge(&mut caller, kept);
    let memory = memory(&caller)?;
    let (all, host) = memory.data_and_store_mut(&mut caller);
    let written = bytes(all, address, length)?;
    let proposal = written.get(..kept).unwrap_or_default();
    // One that is too large is refused, whatever it says.
    if proposal.len() == written.len() {
        text(proposal)?;
    }
    let cleaning = match call {
        HostCall::ResponsePropose => ProposalLimits::cleaning(proposal),
        _ => 0,
    };
    let given = match host.surroundings.propose(call, proposal) {
        Ok(()) => TAKEN,
        Err(refusal) => {
            *host.refused.entry(refusal).or_default() += 1;
            refusal.number()
        }
    };
    host.late = Instant::now() >= host.deadline;
    let late = host.late;
    work(&mut caller, cleaning);
    (!late)
        .then_some(given)
        .ok_or_else(|| Error::new("its time was over after a proposal"))
}
