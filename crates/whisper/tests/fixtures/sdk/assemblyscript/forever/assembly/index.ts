// Never ends handling a request.

import { RequestReceived } from "@whispercms/sdk";

let turns: i32 = 0;

export function requestReceived(request: RequestReceived): void {
  while (request.path.length > 0) {
    turns++;
  }
}
