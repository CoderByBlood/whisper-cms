/**
 * Events that plugins define for each other: the command `whispercms:plugin-events.emit`, and what the
 * classes use that `whisper extension build` writes into a plugin's `assembly/events.ts`
 * (docs/guide/extensions.md, *Events of plugins*).
 */

import { Fields } from "./answer";
import { pluginEventsEmit } from "./host";
import { Json, Kind } from "./json";
import { decimal } from "./number";
import { quoted, utf8 } from "./text";

/**
 * What the host says to an event that is emitted. One that is not taken is no failure, and the plugin may
 * go on. A later version of the host may have reasons with other numbers.
 */
export enum Emitted {
  /** The site does not grant `emit-events`. */
  Denied = -2,
  /** Nothing can be emitted where it was: in `start`, or while handling an event of a plugin. */
  OutOfPhase = -1,
  /** It was taken. */
  Taken = 0,
  /** It is not written as an event is. */
  Malformed = 1,
  /** The handler emitted 16, which is as many as it may. */
  TooMany = 2,
  /** It has more than 16 KB, or one of its values more than 4 KB. */
  TooLarge = 3,
  /** The plugin's manifest does not declare it. */
  NotDeclared = 4,
  /** Its values are not those that the manifest declares, or a number is not finite. */
  Values = 5,
}

/** `value` as JSON; `null`, which no event has, for a number that is not finite. */
function written(value: f64): string {
  if (value == 0 && reinterpret<i64>(value) < 0) return "-0.0";
  return isFinite(value) ? value.toString() : "null";
}

/** The values of an event of a plugin, each by its name. Only the classes in `events.ts` use it. */
export class PluginValues {
  /** What is sent. */
  private fields: Fields = new Fields();
  /** The first thing that could not be read, as `<name> <what>`. */
  problem: string | null = null;

  constructor(
    /** What was read. */
    private data: Json = new Json(),
  ) {}

  /** Adds a text. */
  addText(name: string, value: string): void {
    this.fields.set<string>(name, value);
  }

  /** Adds a whole number. */
  addInteger(name: string, value: i64): void {
    this.fields.set<i64>(name, value);
  }

  /** Adds a number. */
  addNumber(name: string, value: f64): void {
    this.fields.written(name, written(value));
  }

  /** Adds a boolean. */
  addBoolean(name: string, value: bool): void {
    this.fields.set<bool>(name, value);
  }

  /** Adds a list of texts. */
  addTexts(name: string, value: string[]): void {
    this.list<string>(name, value, (one: string): string => quoted(one));
  }

  /** Adds a list of whole numbers. */
  addIntegers(name: string, value: i64[]): void {
    this.list<i64>(name, value, (one: i64): string => one.toString());
  }

  /** Adds a list of numbers. */
  addNumbers(name: string, value: f64[]): void {
    this.list<f64>(name, value, (one: f64): string => written(one));
  }

  /** Adds a list of booleans. */
  addBooleans(name: string, value: bool[]): void {
    this.list<bool>(name, value, (one: bool): string => (one ? "true" : "false"));
  }

  /** Adds a list, each of whose items `write` writes. */
  private list<T>(name: string, value: T[], write: (one: T) => string): void {
    let out = "[";
    for (let index = 0; index < value.length; index++) {
      if (index > 0) out += ",";
      out += write(value[index]);
    }
    this.fields.written(name, out + "]");
  }

  /** Sends the event `event` with what was added. */
  emit(event: string): Emitted {
    const json = "{\"event\":" + quoted(event) + ",\"data\":" + this.fields.json() + "}";
    const bytes = utf8(json);
    return <Emitted>pluginEventsEmit(changetype<usize>(bytes), bytes.byteLength);
  }

  /** Whether there is a value called `name`. */
  has(name: string): bool {
    return this.data.get(name) != null;
  }

  /** The value called `name`, noting when it is missing or not a `kind`, which is called `type`. */
  private one(name: string, kind: Kind, type: string): Json {
    const value = this.data.get(name);
    if (value != null && value.kind == kind) return value;
    if (this.problem == null) {
      this.problem = name + (value == null ? " is missing" : " is not of the type `" + type + "`");
    }
    return new Json();
  }

  /** The items of the list called `name`, noting when one is not a `kind`. */
  private items(name: string, kind: Kind, type: string): Json[] {
    const items = this.one(name, Kind.Array, type).items;
    for (let index = 0; index < items.length; index++) {
      if (items[index].kind == kind) continue;
      if (this.problem == null) this.problem = name + " is not of the type `" + type + "`";
      return [];
    }
    return items;
  }

  /** The text called `name`. */
  text(name: string): string {
    return this.one(name, Kind.String, "text").text;
  }

  /** The whole number called `name`. */
  integer(name: string): i64 {
    return whole(this.one(name, Kind.Number, "integer"));
  }

  /** The number called `name`. */
  number(name: string): f64 {
    return real(this.one(name, Kind.Number, "number"));
  }

  /** The boolean called `name`. */
  boolean(name: string): bool {
    return this.one(name, Kind.Boolean, "boolean").boolean;
  }

  /** The list of texts called `name`. */
  texts(name: string): string[] {
    return this.items(name, Kind.String, "text[]").map<string>((one: Json): string => one.text);
  }

  /** The list of whole numbers called `name`. */
  integers(name: string): i64[] {
    return this.items(name, Kind.Number, "integer[]").map<i64>((one: Json): i64 => whole(one));
  }

  /** The list of numbers called `name`. */
  numbers(name: string): f64[] {
    return this.items(name, Kind.Number, "number[]").map<f64>((one: Json): f64 => real(one));
  }

  /** The list of booleans called `name`. */
  booleans(name: string): bool[] {
    return this.items(name, Kind.Boolean, "boolean[]").map<bool>((one: Json): bool => one.boolean);
  }
}

/** `value` as a whole number, which the host sends without a fraction or an exponent. */
export function whole(value: Json): i64 {
  return value.whole ? <i64>value.integer : I64.parseInt(value.text);
}

/** `value` as a number. */
export function real(value: Json): f64 {
  return value.whole ? <f64>value.integer : decimal(value.text);
}
