// Logs the path of each request.

import { RequestReceived, log } from "@whispercms/sdk";

export function requestReceived(request: RequestReceived): void {
  log.info(request.path);
}
