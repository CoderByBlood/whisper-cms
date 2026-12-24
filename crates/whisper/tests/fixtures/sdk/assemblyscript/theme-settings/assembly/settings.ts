// Written by `whisper extension build` from `whispercms` of `package.json`; do not change it.

import { SettingValue, grantsSettings, readSetting } from "@whispercms/sdk";

/** The settings of this extension: the values of the site, and the defaults. */
export class Settings {
  /** The settings; `null` when the site does not grant `read-settings`. */
  static read(): Settings | null {
    return grantsSettings("accent") ? new Settings() : null;
  }

  /** The colour of links. */
  get accent(): string {
    return readSetting("accent").text();
  }

  /** The setting `columns`. Only if `hasColumns`. */
  get columns(): i64 {
    return readSetting("columns").integer();
  }

  /** Whether `columns` is there. */
  get hasColumns(): bool {
    return readSetting("columns").given;
  }
}
