// Has no fallback.

import { Answer, Request } from "@whispercms/sdk";

export function home(request: Request): Answer {
  return Answer.page("page");
}
