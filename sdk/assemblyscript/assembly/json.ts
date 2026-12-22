/**
 * A small reader of JSON for the data of events: objects, arrays, strings with every escape of
 * RFC 8259, numbers, booleans, and `null` (specs/024-extension-sdk research R7). It refuses input
 * over a limit, the 16 KiB of events unless another is given, and nesting deeper than 32.
 */

/** The most bytes of an event's data. */
export const MAX_DATA: i32 = 16384;

/** The deepest nesting that is read. */
const MAX_DEPTH: i32 = 32;

/** What a value is. */
export enum Kind {
  /** `null`. */
  Null,
  /** `true` or `false`. */
  Boolean,
  /** A number. */
  Number,
  /** A string. */
  String,
  /** An array. */
  Array,
  /** An object. */
  Object,
}

/** A value of JSON. */
export class Json {
  /** What it is. */
  kind: Kind = Kind.Null;
  /** Its value, when it is a boolean. */
  boolean: bool = false;
  /** Whether it is a whole number of 0 or more that fits 64 bits, when it is a number. */
  whole: bool = false;
  /** Its value, when it is such a number. */
  integer: u64 = 0;
  /** Its value, when it is a string, or a number that is not `whole`, as it is written. */
  text: string = "";
  /** Its items, when it is an array. */
  items: Json[] = [];
  /** Its names, when it is an object, in their order. */
  names: string[] = [];
  /** Its values, when it is an object, in the order of `names`. */
  values: Json[] = [];

  /** The value named `name`, when this is an object that has it; the first, if it has two. */
  get(name: string): Json | null {
    for (let index = 0; index < this.names.length; index++) {
      if (this.names[index] == name) return this.values[index];
    }
    return null;
  }
}

/** Reads `bytes` as one value of JSON, or gives `null` when they are not one, or over `most`. */
export function parse(bytes: Uint8Array, most: i32 = MAX_DATA): Json | null {
  if (bytes.length > most) return null;
  const reader = new Reader(bytes);
  const value = reader.value(0);
  if (value == null) return null;
  reader.space();
  return reader.at == bytes.length ? value : null;
}

/** The four low bytes of `bytes` as four units of UTF-16, little-endian as WebAssembly is. */
// @ts-ignore: decorator
@inline
function widen(bytes: u64): u64 {
  return (
    (bytes & 0xff) |
    ((bytes & 0xff00) << 8) |
    ((bytes & 0xff0000) << 16) |
    ((bytes & 0xff000000) << 24)
  );
}

/** Reads values from bytes, keeping its place. */
class Reader {
  /** The place of the next byte. */
  at: i32 = 0;

  constructor(public bytes: Uint8Array) {}

  /** Whether all bytes are read. */
  done(): bool {
    return this.at >= this.bytes.length;
  }

  /** The next byte, or -1 at the end. */
  peek(): i32 {
    return this.done() ? -1 : <i32>this.bytes[this.at];
  }

  /** Skips spaces, tabs, and ends of lines. */
  space(): void {
    while (!this.done()) {
      const byte = this.peek();
      if (byte != 0x20 && byte != 0x09 && byte != 0x0a && byte != 0x0d) return;
      this.at++;
    }
  }

  /** Reads `word` if it comes next. */
  word(word: string): bool {
    for (let index = 0; index < word.length; index++) {
      if (this.peek() != word.charCodeAt(index)) return false;
      this.at++;
    }
    return true;
  }

  /** Reads one value, at nesting `depth`. */
  value(depth: i32): Json | null {
    if (depth > MAX_DEPTH) return null;
    this.space();
    const byte = this.peek();
    const value = new Json();
    if (byte == 0x7b) return this.object(depth);
    if (byte == 0x5b) return this.array(depth);
    if (byte == 0x22) {
      const text = this.string();
      if (text == null) return null;
      value.kind = Kind.String;
      value.text = text;
      return value;
    }
    if (byte == 0x74 || byte == 0x66) {
      value.kind = Kind.Boolean;
      value.boolean = byte == 0x74;
      return this.word(value.boolean ? "true" : "false") ? value : null;
    }
    if (byte == 0x6e) return this.word("null") ? value : null;
    return this.number();
  }

  /** Reads an object. */
  object(depth: i32): Json | null {
    const value = new Json();
    value.kind = Kind.Object;
    this.at++;
    this.space();
    if (this.peek() == 0x7d) {
      this.at++;
      return value;
    }
    while (true) {
      this.space();
      if (this.peek() != 0x22) return null;
      const name = this.string();
      if (name == null) return null;
      this.space();
      if (this.peek() != 0x3a) return null;
      this.at++;
      const item = this.value(depth + 1);
      if (item == null) return null;
      value.names.push(name);
      value.values.push(item);
      this.space();
      const next = this.peek();
      this.at++;
      if (next == 0x7d) return value;
      if (next != 0x2c) return null;
    }
  }

  /** Reads an array. */
  array(depth: i32): Json | null {
    const value = new Json();
    value.kind = Kind.Array;
    this.at++;
    this.space();
    if (this.peek() == 0x5d) {
      this.at++;
      return value;
    }
    while (true) {
      const item = this.value(depth + 1);
      if (item == null) return null;
      value.items.push(item);
      this.space();
      const next = this.peek();
      this.at++;
      if (next == 0x5d) return value;
      if (next != 0x2c) return null;
    }
  }

  /** Reads a string, with its escapes. */
  string(): string | null {
    this.at++;
    let text = "";
    let run = this.at;
    const base = this.bytes.dataStart;
    const length = this.bytes.length;
    while (this.at < length) {
      // Skips the bytes that need no care, reading memory directly: most of a string.
      let at = this.at;
      let byte: i32 = 0;
      // Any byte beyond ASCII sets its high bit here.
      let high: i32 = 0;
      while (at < length) {
        byte = <i32>load<u8>(base + <usize>at);
        if (byte == 0x22 || byte == 0x5c || byte < 0x20) break;
        high |= byte;
        at++;
      }
      this.at = at;
      if (at >= length) return null;
      if (byte == 0x22) {
        text += this.decode(run, this.at, high < 0x80);
        this.at++;
        return text;
      }
      if (byte < 0x20) return null;
      text += this.decode(run, this.at, high < 0x80);
      this.at++;
      const escape = this.peek();
      this.at++;
      if (escape == 0x22) text += "\"";
      else if (escape == 0x5c) text += "\\";
      else if (escape == 0x2f) text += "/";
      else if (escape == 0x62) text += "\b";
      else if (escape == 0x66) text += "\f";
      else if (escape == 0x6e) text += "\n";
      else if (escape == 0x72) text += "\r";
      else if (escape == 0x74) text += "\t";
      else if (escape == 0x75) {
        const unit = this.hex();
        if (unit < 0) return null;
        text += String.fromCharCode(unit);
      } else return null;
      run = this.at;
    }
    return null;
  }

  /** The text of the bytes from `start` up to `end`, which are UTF-8, and only ASCII if `ascii`. */
  decode(start: i32, end: i32, ascii: bool): string {
    if (end <= start) return "";
    const from = this.bytes.dataStart + <usize>start;
    const count = <usize>(end - start);
    if (!ascii) return String.UTF8.decodeUnsafe(from, count);
    // ASCII, as most of an event's data is, is widened to UTF-16 eight bytes at a time.
    const text = changetype<string>(__new(count << 1, idof<string>()));
    const to = changetype<usize>(text);
    let index: usize = 0;
    while (index + 8 <= count) {
      const bytes = load<u64>(from + index);
      store<u64>(to + (index << 1), widen(bytes));
      store<u64>(to + (index << 1) + 8, widen(bytes >> 32));
      index += 8;
    }
    while (index < count) {
      store<u16>(to + (index << 1), load<u8>(from + index));
      index++;
    }
    return text;
  }

  /** Reads four hexadecimal digits, or gives -1. */
  hex(): i32 {
    let unit = 0;
    for (let index = 0; index < 4; index++) {
      const byte = this.peek();
      this.at++;
      let digit = -1;
      if (byte >= 0x30 && byte <= 0x39) digit = byte - 0x30;
      else if (byte >= 0x61 && byte <= 0x66) digit = byte - 0x61 + 10;
      else if (byte >= 0x41 && byte <= 0x46) digit = byte - 0x41 + 10;
      if (digit < 0) return -1;
      unit = unit * 16 + digit;
    }
    return unit;
  }

  /** Reads a number: whole when it has no sign, fraction, or exponent, and fits 64 bits. */
  number(): Json | null {
    const value = new Json();
    value.kind = Kind.Number;
    value.whole = true;
    const start = this.at;
    if (this.peek() == 0x2d) {
      value.whole = false;
      this.at++;
    }
    const digits = this.at;
    while (this.peek() >= 0x30 && this.peek() <= 0x39) {
      const digit = <u64>(this.peek() - 0x30);
      if (value.integer > (U64.MAX_VALUE - digit) / 10) value.whole = false;
      value.integer = value.integer * 10 + digit;
      this.at++;
    }
    if (this.at == digits) return null;
    if (this.peek() == 0x2e) {
      value.whole = false;
      this.at++;
      if (!this.digits()) return null;
    }
    if (this.peek() == 0x65 || this.peek() == 0x45) {
      value.whole = false;
      this.at++;
      if (this.peek() == 0x2b || this.peek() == 0x2d) this.at++;
      if (!this.digits()) return null;
    }
    if (!value.whole) value.text = this.decode(start, this.at, true);
    return value;
  }

  /** Reads one or more digits. */
  digits(): bool {
    const start = this.at;
    while (this.peek() >= 0x30 && this.peek() <= 0x39) this.at++;
    return this.at > start;
  }
}
