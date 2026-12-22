/** Writing lines to the site's log: the command `whispercms:log.write`. */

import { write as hostWrite } from "./host";
import { utf8 } from "./text";

/** How much a line matters. */
export enum Level {
  /** For the plugin's developers. */
  Debug = 0,
  /** What happens. */
  Info = 1,
  /** What should be looked at. */
  Warning = 2,
  /** What went wrong. */
  Error = 3,
}

/** What came of writing a line. */
export enum Logged {
  /** It was taken; one over 1,000 bytes was cut. */
  Written = 0,
  /** The site does not grant `log`. */
  Denied = 1,
  /** The invocation wrote as many lines as it may. */
  OverLimit = 2,
}

/** The result of `whispercms:log.write`, as a `Logged`. */
export function logged(code: i32): Logged {
  if (code == 0) return Logged.Written;
  if (code == 1) return Logged.Denied;
  return Logged.OverLimit;
}

/** Writing lines to the site's log, with the plugin's name. */
export namespace log {
  /** Writes `text` at `level`. */
  export function write(level: Level, text: string): Logged {
    const bytes = utf8(text);
    return logged(hostWrite(<i32>level, changetype<usize>(bytes), bytes.byteLength));
  }

  /** Writes `text` at `Level.Debug`. */
  export function debug(text: string): Logged {
    return write(Level.Debug, text);
  }

  /** Writes `text` at `Level.Info`. */
  export function info(text: string): Logged {
    return write(Level.Info, text);
  }

  /** Writes `text` at `Level.Warning`. */
  export function warning(text: string): Logged {
    return write(Level.Warning, text);
  }

  /** Writes `text` at `Level.Error`. */
  export function error(text: string): Logged {
    return write(Level.Error, text);
  }
}
