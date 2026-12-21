// Has two handlers for one event.

import { RequestReceived, log } from "@whispercms/sdk";

export function requestReceived(request: RequestReceived): void {
  log.info(request.path);
}

export function requestReceived(request: RequestReceived): void {
  log.debug(request.path);
}
