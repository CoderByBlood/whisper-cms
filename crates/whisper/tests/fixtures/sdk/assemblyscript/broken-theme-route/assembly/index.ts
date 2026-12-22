// Has two routes for the same addresses.

import { Answer, Request } from "@whispercms/sdk";

export function fallback(request: Request): Answer {
  return Answer.page("page");
}

export function one(request: Request): Answer {
  return Answer.page("page");
}

export function two(request: Request): Answer {
  return Answer.page("page");
}
