// Written by `whisper extension build` from `whispercms` of `package.json`; do not change it.

import { PluginValues } from "@whispercms/sdk";

/** The event `fixtures/emitter:everything.sent`. */
export class EverythingSent {
  /** Its name. */
  static readonly NAME: string = "fixtures/emitter:everything.sent";
  /** The value `text`. */
  text: string;
  /** The value `integer`. */
  integer: i64;
  /** The value `number`. */
  number: f64;
  /** The value `yes`. */
  yes: bool;
  /** The value `texts`. */
  texts: string[];
  /** The value `integers`. */
  integers: i64[];
  /** The value `numbers`. */
  numbers: f64[];
  /** The value `answers`. */
  answers: bool[];
  /** The value `maybe_text`; `null` when it is missing. */
  maybe_text: string | null = null;
  /** The value `maybe_integer`, if `hasMaybe_integer`. */
  maybe_integer: i64 = 0;
  /** Whether `maybe_integer` is there. */
  hasMaybe_integer: bool = false;
  /** The value `maybe_number`, if `hasMaybe_number`. */
  maybe_number: f64 = 0;
  /** Whether `maybe_number` is there. */
  hasMaybe_number: bool = false;
  /** The value `maybe_yes`, if `hasMaybe_yes`. */
  maybe_yes: bool = false;
  /** Whether `maybe_yes` is there. */
  hasMaybe_yes: bool = false;
  /** The value `maybe_texts`; `null` when it is missing. */
  maybe_texts: string[] | null = null;
  /** The value `maybe_integers`; `null` when it is missing. */
  maybe_integers: i64[] | null = null;
  /** The value `maybe_numbers`; `null` when it is missing. */
  maybe_numbers: f64[] | null = null;
  /** The value `maybe_answers`; `null` when it is missing. */
  maybe_answers: bool[] | null = null;

  constructor(text: string, integer: i64, number: f64, yes: bool, texts: string[], integers: i64[], numbers: f64[], answers: bool[]) {
    this.text = text;
    this.integer = integer;
    this.number = number;
    this.yes = yes;
    this.texts = texts;
    this.integers = integers;
    this.numbers = numbers;
    this.answers = answers;
  }

  /** Reads it from its values; only what the build writes calls it. */
  static read(values: PluginValues): EverythingSent {
    const event = new EverythingSent(values.text("text"), values.integer("integer"), values.number("number"), values.boolean("yes"), values.texts("texts"), values.integers("integers"), values.numbers("numbers"), values.booleans("answers"));
    if (values.has("maybe_text")) {
      event.maybe_text = values.text("maybe_text");
    }
    if (values.has("maybe_integer")) {
      event.maybe_integer = values.integer("maybe_integer");
      event.hasMaybe_integer = true;
    }
    if (values.has("maybe_number")) {
      event.maybe_number = values.number("maybe_number");
      event.hasMaybe_number = true;
    }
    if (values.has("maybe_yes")) {
      event.maybe_yes = values.boolean("maybe_yes");
      event.hasMaybe_yes = true;
    }
    if (values.has("maybe_texts")) {
      event.maybe_texts = values.texts("maybe_texts");
    }
    if (values.has("maybe_integers")) {
      event.maybe_integers = values.integers("maybe_integers");
    }
    if (values.has("maybe_numbers")) {
      event.maybe_numbers = values.numbers("maybe_numbers");
    }
    if (values.has("maybe_answers")) {
      event.maybe_answers = values.booleans("maybe_answers");
    }
    return event;
  }
}

/** The event `fixtures/emitter:numbers.sent`. */
export class EmitterNumbers {
  /** Its name. */
  static readonly NAME: string = "fixtures/emitter:numbers.sent";
  /** The value `numbers`. */
  numbers: f64[];

  constructor(numbers: f64[]) {
    this.numbers = numbers;
  }

  /** Reads it from its values; only what the build writes calls it. */
  static read(values: PluginValues): EmitterNumbers {
    const event = new EmitterNumbers(values.numbers("numbers"));
    return event;
  }
}
