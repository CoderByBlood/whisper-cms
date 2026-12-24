// Emits events with every type of value, and logs what the host says to each as `name=number`: 0 when it was
// taken. The Rust fixture of the same name does the same (specs/081-plugin-events SC-009).

import { Emitted, SystemStarted, log } from "@whispercms/sdk";
import { EverythingSent, NothingSent, NumbersSent } from "./events";

// Logs what came of the event `name`.
function tell(name: string, result: Emitted): void {
  log.warning(name + "=" + (<i32>result).toString());
}

export function start(): void {
  tell("start", new NothingSent().emit());
}

function everything(text: string, texts: string[]): EverythingSent {
  return new EverythingSent(text, i64.MIN_VALUE, 0.1, true, texts, [i64.MAX_VALUE, 0, -1], [12.5, -3.0], [true, false]);
}

const TEXT: string = "Ü \"q\" \\ 😀\n.";
const TEXTS: string[] = ["a", "", "ß"];

export function systemStarted(_: SystemStarted): void {
  const all = everything(TEXT, TEXTS);
  all.maybe_text = "there";
  all.maybe_integer = 7;
  all.hasMaybe_integer = true;
  all.maybe_number = 0;
  all.hasMaybe_number = true;
  all.maybe_yes = false;
  all.hasMaybe_yes = true;
  all.maybe_texts = ["b"];
  all.maybe_integers = [];
  all.maybe_numbers = [1e21];
  all.maybe_answers = [false];
  tell("everything", all.emit());
  tell("less", everything(TEXT, TEXTS).emit());
  const hard: f64[] = [
    5e-324, f64.MAX_VALUE, 2.2250738585072014e-308, 2.225073858507201e-308, -0.0, 1e-7, 123456789012345680.0,
    9007199254740993.0, 1e23, 8.98846567431158e307,
  ];
  tell("hard", new NumbersSent(hard).emit());
  tell("random", new NumbersSent(random(81, 40)).emit());
  tell("random", new NumbersSent(random(3, 40)).emit());
  tell("values", new NumbersSent([1, NaN]).emit());
  tell("too large", everything("x".repeat(4095), TEXTS).emit());
  const long = "x".repeat(4000);
  const whole = everything(long, [long]);
  whole.maybe_text = long;
  whole.maybe_texts = [long];
  whole.maybe_integers = new Array<i64>(100).fill(i64.MIN_VALUE);
  tell("too large", whole.emit());
  // Those that were refused do not count.
  for (let count = 6; count <= 16; count++) tell("nothing", new NothingSent().emit());
  tell("too many", new NothingSent().emit());
}

// Numbers whose bits are as good as random, `count` of them, from `seed`, which must not be 0.
function random(seed: u64, count: i32): f64[] {
  const numbers: f64[] = [];
  for (let index = 0; index < count; index++) {
    seed ^= seed << 13;
    seed ^= seed >> 7;
    seed ^= seed << 17;
    // Between about 2^-64 and 2^64.
    const exponent: u64 = 959 + ((seed >> 52) & 127);
    numbers.push(reinterpret<f64>((seed & 0x800fffffffffffff) | (exponent << 52)));
  }
  return numbers;
}
