// Calls the host where nothing may.

import { RequestReceived, log } from "@whispercms/sdk";

log.info("loaded");

export function requestReceived(request: RequestReceived): void {
  log.info(request.path);
}
