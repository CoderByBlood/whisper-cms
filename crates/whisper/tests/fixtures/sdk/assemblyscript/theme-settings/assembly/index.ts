// Shows its settings, which the handler and the template read.

import { Answer, Request } from "@whispercms/sdk";
import { Settings } from "./settings";

export function fallback(request: Request): Answer {
  const settings = Settings.read();
  const columns = settings != null && settings.hasColumns ? settings.columns : 1;
  return Answer.page("page").with("doubled", columns * 2);
}
