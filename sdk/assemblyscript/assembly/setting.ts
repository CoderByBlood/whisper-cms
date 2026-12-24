/**
 * Settings of an extension, which a site gives values: the command `whispercms:settings.read`, and what the
 * classes use that `whisper extension build` writes into `assembly/settings.ts`
 * (docs/guide/extensions.md, *Settings*).
 */

import { settingsRead } from "./host";
import { Json, Kind, parse } from "./json";
import { log } from "./log";
import { real, whole } from "./plugin-events";
import { utf8 } from "./text";
import { MAX_GIVEN, bytes } from "./theme";

/** What the host says when the site does not grant `read-settings`. */
const DENIED: i32 = -2;

/** What the host says of a setting without a value. */
const NONE: i32 = -3;

/** The room for a value that is read at once; a longer one is read a second time. */
const ROOM: i32 = 256;

/** The name of the setting that is asked for, in UTF-8. */
let wanted: ArrayBuffer = new ArrayBuffer(0);

/** What the host said last. */
let said: i32 = 0;

/** Asks for the setting `wanted`. */
function ask(address: usize, capacity: i32): i32 {
  said = settingsRead(changetype<usize>(wanted), wanted.byteLength, address, capacity);
  return said;
}

/** Writes why the setting `name` could not be read at the error level, and traps. */
function unreadable(name: string): void {
  log.error("the setting `" + name + "` could not be read as `package.json` declares it");
  unreachable();
}

/** The value of a setting, or of a field of a group. Only the classes in `settings.ts` use it. */
export class SettingValue {
  constructor(
    /** The name, for messages. */
    private name: string,
    /** The value; `null` when there is none. */
    private value: Json | null,
  ) {}

  /** Whether there is a value. */
  get given(): bool {
    return this.value != null;
  }

  /** The value, which must be of the `kind`. */
  private of(kind: Kind): Json {
    const value = this.value;
    if (value != null && value.kind == kind) return value;
    unreadable(this.name);
    return new Json();
  }

  /** The items of the list, each of which must be of the `kind`. */
  private items(kind: Kind): Json[] {
    const items = this.of(Kind.Array).items;
    for (let index = 0; index < items.length; index++) {
      if (items[index].kind != kind) unreadable(this.name);
    }
    return items;
  }

  /** The text. */
  text(): string {
    return this.of(Kind.String).text;
  }

  /** The whole number. */
  integer(): i64 {
    return whole(this.of(Kind.Number));
  }

  /** The number. */
  decimal(): f64 {
    return real(this.of(Kind.Number));
  }

  /** The boolean. */
  boolean(): bool {
    return this.of(Kind.Boolean).boolean;
  }

  /** The list of texts. */
  texts(): string[] {
    return this.items(Kind.String).map<string>((one: Json): string => one.text);
  }

  /** The list of whole numbers. */
  integers(): i64[] {
    return this.items(Kind.Number).map<i64>((one: Json): i64 => whole(one));
  }

  /** The list of numbers. */
  decimals(): f64[] {
    return this.items(Kind.Number).map<f64>((one: Json): f64 => real(one));
  }

  /** The list of booleans. */
  booleans(): bool[] {
    return this.items(Kind.Boolean).map<bool>((one: Json): bool => one.boolean);
  }

  /** The entries of the group. */
  entries(): SettingValue[] {
    const items = this.items(Kind.Object);
    const entries: SettingValue[] = [];
    for (let index = 0; index < items.length; index++) {
      entries.push(new SettingValue(this.name, items[index]));
    }
    return entries;
  }

  /** The value of the field `name` of the entry. */
  field(name: string): SettingValue {
    return new SettingValue(this.name + "." + name, this.of(Kind.Object).get(name));
  }
}

/** Whether the site grants `read-settings`, asked with the name of any setting. */
export function grantsSettings(name: string): bool {
  wanted = utf8(name);
  return ask(0, 0) != DENIED;
}

/** The value of the setting `name`: that of the site, or its default. */
export function readSetting(name: string): SettingValue {
  wanted = utf8(name);
  const data = bytes(ROOM, ask);
  if (data == null) {
    if (said != NONE) unreadable(name);
    return new SettingValue(name, null);
  }
  const value = parse(data, MAX_GIVEN);
  if (value == null) unreadable(name);
  return new SettingValue(name, value);
}
