// Logs the path of each request, when it may.

import { Logged, RequestReceived, log } from "@whispercms/sdk";

export function requestReceived(request: RequestReceived): void {
  if (log.info(request.path) == Logged.Denied) {
    // Without the log, there is nothing else to do.
  }
}
