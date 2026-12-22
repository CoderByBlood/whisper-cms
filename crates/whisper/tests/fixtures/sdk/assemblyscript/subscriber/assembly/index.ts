// Logs the values of each event that the emitter sends, with the bits of every number. The Rust fixture of
// the same name does the same (specs/081-plugin-events SC-009).

import { log } from "@whispercms/sdk";
import { EmitterNumbers, EverythingSent } from "./events";

function list<T>(items: T[]): string {
  return "[" + items.map<string>((item: T): string => item.toString()).join(",") + "]";
}

function bit(number: f64): string {
  return reinterpret<u64>(number).toString();
}

function bits(numbers: f64[]): string {
  return "[" + numbers.map<string>((number: f64): string => bit(number)).join(",") + "]";
}

export function everythingSent(event: EverythingSent): void {
  const text = event.maybe_text;
  const texts = event.maybe_texts;
  const integers = event.maybe_integers;
  const numbers = event.maybe_numbers;
  const answers = event.maybe_answers;
  log.warning([
    event.text.replaceAll("\n", "|"),
    event.integer.toString(),
    bit(event.number),
    event.yes.toString(),
    list<string>(event.texts),
    list<i64>(event.integers),
    bits(event.numbers),
    list<bool>(event.answers),
    text == null ? "-" : text,
    event.hasMaybe_integer ? event.maybe_integer.toString() : "-",
    event.hasMaybe_number ? bit(event.maybe_number) : "-",
    event.hasMaybe_yes ? event.maybe_yes.toString() : "-",
    texts == null ? "-" : list<string>(texts),
    integers == null ? "-" : list<i64>(integers),
    numbers == null ? "-" : bits(numbers),
    answers == null ? "-" : list<bool>(answers),
  ].join(" "));
}

export function emitterNumbers(event: EmitterNumbers): void {
  log.warning(bits(event.numbers));
}
