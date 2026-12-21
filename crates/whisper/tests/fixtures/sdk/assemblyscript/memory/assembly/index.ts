// Takes more memory than it may.

import { RequestReceived, log } from "@whispercms/sdk";

export function requestReceived(request: RequestReceived): void {
  const large = new Uint8Array(128 << 20);
  log.info(request.path + " " + large.length.toString());
}
