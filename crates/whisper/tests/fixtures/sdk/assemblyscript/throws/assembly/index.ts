// Throws on every request.

import { RequestReceived } from "@whispercms/sdk";

export function requestReceived(request: RequestReceived): void {
  throw new Error("no handler for " + request.path);
}
