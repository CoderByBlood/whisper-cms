// Written by `whisper extension build` from `whispercms` of `package.json`; do not change it.

import { SettingValue, grantsSettings, readSetting } from "@whispercms/sdk";

/** The settings of this extension: the values of the site, and the defaults. */
export class Settings {
  /** The settings; `null` when the site does not grant `read-settings`. */
  static read(): Settings | null {
    return grantsSettings("word") ? new Settings() : null;
  }

  /** A word. */
  get word(): string {
    return readSetting("word").text();
  }
}
