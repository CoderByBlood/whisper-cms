// Reads an event where there is none.

import { RequestReceived, events, log } from "@whispercms/sdk";

export function start(): void {
  if (events.read<RequestReceived>() == null) {
    const reason = events.lastError;
    log.warning(reason == null ? "" : reason);
  }
}

export function requestReceived(request: RequestReceived): void {
  log.info(request.path);
}
