// Says what is published, changed, and taken away, each with the title that is found at its address now. The Rust
// fixture of the same name says the same (specs/039-live-content-updates contracts/sdk.md).

import { ContentChange, ContentChanged, SystemStarted, SystemStopping, log, site } from "@whispercms/sdk";

// The title of the item at `address`, or why there is none.
function title(address: string): string {
  const item = site.item(address);
  const error = site.lastError;
  if (error != null) return error;
  return item == null ? "nothing" : item.title;
}

export function systemStarted(_: SystemStarted): void {
  log.info("started with " + title("/about/"));
}

export function systemStopping(_: SystemStopping): void {
  log.info("stopping with " + title("/about/"));
}

export function contentChanged(changed: ContentChanged): void {
  for (let index = 0; index < changed.changes.length; index++) {
    const one: ContentChange = changed.changes[index];
    const former = one.former;
    const from = former == null ? "" : " from " + former;
    const told = one.change + " " + one.kind + " " + one.address + from;
    const part = changed.part.toString() + " of " + changed.parts.toString();
    log.info(told + ": " + title(one.address) + ", " + part);
  }
}
