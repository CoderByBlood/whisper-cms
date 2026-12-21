// Handles an event with another event's data.

import { SystemStarted, log } from "@whispercms/sdk";

export function requestReceived(started: SystemStarted): void {
  log.info(started.commit);
}
