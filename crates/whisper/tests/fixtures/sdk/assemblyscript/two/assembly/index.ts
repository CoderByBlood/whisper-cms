// Logs requests, and the start of the server.

import { RequestReceived, SystemStarted, log } from "@whispercms/sdk";

export function requestReceived(request: RequestReceived): void {
  log.info(request.path);
}

export function systemStarted(started: SystemStarted): void {
  log.info(started.commit);
}
