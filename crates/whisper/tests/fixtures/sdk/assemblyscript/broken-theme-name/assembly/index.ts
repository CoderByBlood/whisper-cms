// Names a route that there is not.

import { Answer, Request } from "@whispercms/sdk";

export function fallback(request: Request): Answer {
  return Answer.page("page");
}

export function frontPage(request: Request): Answer {
  return Answer.page("page");
}
