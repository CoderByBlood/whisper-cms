// Names an event that does not exist.

import { RequestReceived, log } from "@whispercms/sdk";

export function requestRecieved(request: RequestReceived): void {
  log.info(request.path);
}
