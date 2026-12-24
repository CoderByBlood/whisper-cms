/** Writing text for the host: as a string of JSON, and as UTF-8. Most text is handled four units at a time. */

/** The lowest bit of each unit. */
const LOW: u64 = 0x0001000100010001;

/** The highest bit of each unit. */
const HIGH: u64 = 0x8000800080008000;

/** Not 0 if any of the four units of UTF-16 in `units` is 0. */
// @ts-ignore: decorator
@inline
function zero(units: u64): u64 {
  return (units - LOW) & ~units & HIGH;
}

/** Whether a string of JSON has the four `units` as they are: no control character, `"`, or `\`. */
// @ts-ignore: decorator
@inline
function plain(units: u64): bool {
  const control = zero(units & (LOW * 0xffe0));
  return (control | zero(units ^ (LOW * 0x22)) | zero(units ^ (LOW * 0x5c))) == 0;
}

/** `text` as a string of JSON. */
export function quoted(text: string): string {
  const units = changetype<usize>(text);
  const length = text.length;
  let out = "\"";
  let run = 0;
  let index = 0;
  while (index < length) {
    const end = min(index + 4, length);
    if (index + 4 == end && plain(load<u64>(units + (<usize>index << 1)))) {
      index = end;
      continue;
    }
    for (; index < end; index++) {
      const unit = text.charCodeAt(index);
      if (unit >= 0x20 && unit != 0x22 && unit != 0x5c) continue;
      out += text.substring(run, index);
      if (unit == 0x22) out += "\\\"";
      else if (unit == 0x5c) out += "\\\\";
      else out += "\\u00" + (unit < 0x10 ? "0" : "1") + "0123456789abcdef".charAt(unit & 15);
      run = index + 1;
    }
  }
  return out + text.substring(run) + "\"";
}

/** `text` as UTF-8. */
export function utf8(text: string): ArrayBuffer {
  const units = changetype<usize>(text);
  const length = <usize>text.length;
  const bytes = new ArrayBuffer(<i32>length);
  const to = changetype<usize>(bytes);
  let index: usize = 0;
  // ASCII, as most text is, is one byte for each unit.
  for (; index + 4 <= length; index += 4) {
    const four = load<u64>(units + (index << 1));
    if ((four & (LOW * 0xff80)) != 0) return String.UTF8.encode(text);
    const pairs = four | (four >> 8);
    store<u32>(to + index, <u32>((pairs & 0xffff) | ((pairs >> 16) & 0xffff0000)));
  }
  for (; index < length; index++) {
    const unit = load<u16>(units + (index << 1));
    if (unit >= 0x80) return String.UTF8.encode(text);
    store<u8>(to + index, unit);
  }
  return bytes;
}

/** Whether `bytes` are UTF-8. */
export function isUtf8(bytes: Uint8Array): bool {
  const length = bytes.length;
  let index = 0;
  while (index < length) {
    const first = <u32>bytes[index++];
    if (first < 0x80) continue;
    // How many bytes follow, and the bounds of the next one, which leave out what is written longer than
    // it needs to be, surrogates, and what is no character.
    let more = 1;
    let low: u32 = 0x80;
    let high: u32 = 0xbf;
    if (first < 0xc2 || first > 0xf4) return false;
    if (first >= 0xf0) {
      more = 3;
      if (first == 0xf0) low = 0x90;
      if (first == 0xf4) high = 0x8f;
    } else if (first >= 0xe0) {
      more = 2;
      if (first == 0xe0) low = 0xa0;
      if (first == 0xed) high = 0x9f;
    }
    if (index + more > length) return false;
    for (; more > 0; more--) {
      const next = <u32>bytes[index++];
      if (next < low || next > high) return false;
      low = 0x80;
      high = 0xbf;
    }
  }
  return true;
}
