// Written by `whisper extension build` from `whispercms` of `package.json`; do not change it.

import { SettingValue, grantsSettings, readSetting } from "@whispercms/sdk";

/** An entry of the setting `rates`. */
export class Rate {
  /** Two letters, such as `AT`. */
  country: string = "";
  /** The value `price`. */
  price: f64 = 0;
  /** The value `free_above`. Only if `hasFreeAbove`. */
  freeAbove: i64 = 0;
  /** Whether `freeAbove` is there. */
  hasFreeAbove: bool = false;
  /** The value `express`. Only if `hasExpress`. */
  express: bool = false;
  /** Whether `express` is there. */
  hasExpress: bool = false;
  /** The value `zones`. `null` when there is none. */
  zones: i64[] | null = null;
  /** The value `type`. `null` when there is none. */
  type: string | null = null;

  /** Reads one; only what the build writes calls it. */
  static read(entry: SettingValue): Rate {
    const read = new Rate();
    read.country = entry.field("country").text();
    read.price = entry.field("price").decimal();
    if (entry.field("free_above").given) {
      read.freeAbove = entry.field("free_above").integer();
      read.hasFreeAbove = true;
    }
    if (entry.field("express").given) {
      read.express = entry.field("express").boolean();
      read.hasExpress = true;
    }
    if (entry.field("zones").given) {
      read.zones = entry.field("zones").integers();
    }
    if (entry.field("type").given) {
      read.type = entry.field("type").text();
    }
    return read;
  }
}

/** An entry of the setting `shops`. */
export class Shops {
  /** The value `name`. `null` when there is none. */
  name: string | null = null;

  /** Reads one; only what the build writes calls it. */
  static read(entry: SettingValue): Shops {
    const read = new Shops();
    if (entry.field("name").given) {
      read.name = entry.field("name").text();
    }
    return read;
  }
}

/** The settings of this extension: the values of the site, and the defaults. */
export class Settings {
  /** The settings; `null` when the site does not grant `read-settings`. */
  static read(): Settings | null {
    return grantsSettings("currency") ? new Settings() : null;
  }

  /** The currency of all prices. */
  get currency(): string {
    return readSetting("currency").text();
  }

  /** How many days a customer has to pay. */
  get days(): i64 {
    return readSetting("days").integer();
  }

  /** The setting `share_of_all`. Only if `hasShareOfAll`. */
  get shareOfAll(): f64 {
    return readSetting("share_of_all").decimal();
  }

  /** Whether `shareOfAll` is there. */
  get hasShareOfAll(): bool {
    return readSetting("share_of_all").given;
  }

  /** The setting `loud`. Only if `hasLoud`. */
  get loud(): bool {
    return readSetting("loud").boolean();
  }

  /** Whether `loud` is there. */
  get hasLoud(): bool {
    return readSetting("loud").given;
  }

  /** The setting `title`. `null` when there is none. */
  get title(): string | null {
    const value = readSetting("title");
    return value.given ? value.text() : null;
  }

  /** The setting `footer`. */
  get footer(): string {
    return readSetting("footer").text();
  }

  /** The setting `tags`. `null` when there is none. */
  get tags(): string[] | null {
    const value = readSetting("tags");
    return value.given ? value.texts() : null;
  }

  /** The setting `sizes`. */
  get sizes(): i64[] {
    return readSetting("sizes").integers();
  }

  /** The setting `ratios`. `null` when there is none. */
  get ratios(): f64[] | null {
    const value = readSetting("ratios");
    return value.given ? value.decimals() : null;
  }

  /** The setting `answers`. `null` when there is none. */
  get answers(): bool[] | null {
    const value = readSetting("answers");
    return value.given ? value.booleans() : null;
  }

  /** The setting `since`. */
  get since(): string {
    return readSetting("since").text();
  }

  /** The setting `accent`. */
  get accent(): string {
    return readSetting("accent").text();
  }

  /** The setting `terms`. `null` when there is none. */
  get terms(): string | null {
    const value = readSetting("terms");
    return value.given ? value.text() : null;
  }

  /** The setting `logo`. `null` when there is none. */
  get logo(): string | null {
    const value = readSetting("logo");
    return value.given ? value.text() : null;
  }

  /** What sending costs. */
  get rates(): Rate[] {
    return readSetting("rates").entries().map<Rate>((entry: SettingValue): Rate => Rate.read(entry));
  }

  /** The setting `shops`. `null` when there is none. */
  get shops(): Shops[] | null {
    const value = readSetting("shops");
    return value.given ? value.entries().map<Shops>((entry: SettingValue): Shops => Shops.read(entry)) : null;
  }
}
