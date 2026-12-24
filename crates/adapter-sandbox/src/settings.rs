//! What a module calls to read the settings of its extension: `whispercms:settings`
//! (specs/029-extension-configuration contracts/host-interface.md).

use domain::extension::{Access, Capability, HostCall};
use domain::setting::{Reading, SettingName};
use wasmi::{Caller, Error, Linker};

use crate::host::{Host, bytes, charge, copy, memory, refusal};

/// The module of the function here.
pub const MODULES: [&str; 1] = [SETTINGS];
const SETTINGS: &str = "whispercms:settings";

/// The setting has no value.
const NO_VALUE: i32 = -3;
/// The extension declares no such setting.
const UNKNOWN: i32 = -4;

/// Offers the function to a module as `access` has its capability, granted or denied.
pub fn link<S>(linker: &mut Linker<Host<'_, S>>, access: &Access) {
    let capability = Capability::ReadSettings;
    let granted = access.granted().contains(&capability);
    if granted || access.denied().contains(&capability) {
        let function = move |mut caller: Caller<'_, Host<'_, S>>,
                             name: u32,
                             length: u32,
                             address: u32,
                             capacity: u32| {
            let needs = [(capability, granted)];
            match refusal(&mut caller, HostCall::SettingsRead, &needs) {
                Some(refused) => Ok(refused),
                None => read(caller, (name, length), address, capacity),
            }
        };
        // It fails only for a name that is there already.
        let _ = linker.func_wrap(SETTINGS, "read", function);
    }
}

/// Copies the value of the setting whose name is `length` bytes at `name`, as `whispercms:events.read` copies.
fn read<S>(
    mut caller: Caller<'_, Host<'_, S>>,
    (name, length): (u32, u32),
    address: u32,
    capacity: u32,
) -> Result<i32, Error> {
    // More bytes than this are no name, whatever they say.
    let looked_at = (length as usize).min(SettingName::MAX + 1);
    let memory = memory(&caller)?;
    let (all, host) = memory.data_and_store_mut(&mut caller);
    let name = bytes(all, name, length)?;
    let name = name.get(..looked_at).unwrap_or_default();
    let name = std::str::from_utf8(name).ok();
    let settings = host.settings.zip(name);
    let found = settings.map_or(Reading::Unknown, |(settings, name)| settings.read(name));
    let given = match found {
        Reading::Value(value) => {
            host.setting = value;
            return copy(caller, looked_at, address, capacity, |host| {
                host.setting.as_bytes()
            });
        }
        Reading::NoValue => NO_VALUE,
        Reading::Unknown => UNKNOWN,
    };
    charge(&mut caller, looked_at);
    Ok(given)
}
