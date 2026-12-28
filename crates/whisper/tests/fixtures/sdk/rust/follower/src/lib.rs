//! Says what is published, changed, and taken away, each with the title that is found at its address now. The
//! AssemblyScript fixture of the same name says the same (specs/039-live-content-updates contracts/sdk.md).

use whispercms::{Change, ContentChanged, Host, SystemStarted, SystemStopping};

/// The title of the item at `address`, or why there is none.
fn title(address: &str, host: &impl Host) -> String {
    match host.site().item(address) {
        Ok(Some(item)) => item.title,
        Ok(None) => "nothing".to_owned(),
        Err(error) => error.to_string(),
    }
}

fn on_started(_: &SystemStarted, host: &impl Host) {
    let _ = host.info(&format!("started with {}", title("/about/", host)));
}

fn on_stopping(_: &SystemStopping, host: &impl Host) {
    let _ = host.info(&format!("stopping with {}", title("/about/", host)));
}

fn on_changed(changed: &ContentChanged, host: &impl Host) {
    for one in &changed.changes {
        let how = match one.change {
            Change::Published => "published",
            Change::Changed => "changed",
            Change::Removed => "removed",
        };
        let former = one.former.as_deref().map(|former| format!(" from {former}"));
        let told = format!("{how} {} {}{}", one.kind, one.address, former.unwrap_or_default());
        let part = format!("{} of {}", changed.part, changed.parts);
        let _ = host.info(&format!("{told}: {}, {part}", title(&one.address, host)));
    }
}

whispercms::plugin! {
    system_started: on_started,
    system_stopping: on_stopping,
    content_changed: on_changed,
}
