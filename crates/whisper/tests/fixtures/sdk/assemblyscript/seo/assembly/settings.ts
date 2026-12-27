// Written by `whisper extension build` from `whispercms` of `package.json`; do not change it.

import { SettingValue, grantsSettings, readSetting } from "@whispercms/sdk";

/** The settings of this extension: the values of the site, and the defaults. */
export class Settings {
  /** The settings; `null` when the site does not grant `read-settings`. */
  static read(): Settings | null {
    return grantsSettings("origin") ? new Settings() : null;
  }

  /** The address of the site, such as `https://example.com`, for previews, which need whole addresses. `null` when there is none. */
  get origin(): string | null {
    const value = readSetting("origin");
    return value.given ? value.text() : null;
  }
}
