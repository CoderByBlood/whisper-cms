// Written by `whisper extension build` from `whispercms` of `package.json`; do not change it.

import { Emitted, PluginValues } from "@whispercms/sdk";

/** Has every type of value. */
export class EverythingSent {
  /** Its name. */
  static readonly NAME: string = "everything.sent";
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

  /** Sends it to the plugins that listen to it, after the handlers of the current event. */
  emit(): Emitted {
    const values = new PluginValues();
    values.addText("text", this.text);
    values.addInteger("integer", this.integer);
    values.addNumber("number", this.number);
    values.addBoolean("yes", this.yes);
    values.addTexts("texts", this.texts);
    values.addIntegers("integers", this.integers);
    values.addNumbers("numbers", this.numbers);
    values.addBooleans("answers", this.answers);
    const maybe_text_ = this.maybe_text;
    if (maybe_text_ != null) values.addText("maybe_text", maybe_text_);
    if (this.hasMaybe_integer) values.addInteger("maybe_integer", this.maybe_integer);
    if (this.hasMaybe_number) values.addNumber("maybe_number", this.maybe_number);
    if (this.hasMaybe_yes) values.addBoolean("maybe_yes", this.maybe_yes);
    const maybe_texts_ = this.maybe_texts;
    if (maybe_texts_ != null) values.addTexts("maybe_texts", maybe_texts_);
    const maybe_integers_ = this.maybe_integers;
    if (maybe_integers_ != null) values.addIntegers("maybe_integers", maybe_integers_);
    const maybe_numbers_ = this.maybe_numbers;
    if (maybe_numbers_ != null) values.addNumbers("maybe_numbers", maybe_numbers_);
    const maybe_answers_ = this.maybe_answers;
    if (maybe_answers_ != null) values.addBooleans("maybe_answers", maybe_answers_);
    return values.emit(EverythingSent.NAME);
  }
}

/** Has only numbers. */
export class NumbersSent {
  /** Its name. */
  static readonly NAME: string = "numbers.sent";
  /** The value `numbers`. */
  numbers: f64[];

  constructor(numbers: f64[]) {
    this.numbers = numbers;
  }

  /** Sends it to the plugins that listen to it, after the handlers of the current event. */
  emit(): Emitted {
    const values = new PluginValues();
    values.addNumbers("numbers", this.numbers);
    return values.emit(NumbersSent.NAME);
  }
}

/** The event `nothing.sent`. */
export class NothingSent {
  /** Its name. */
  static readonly NAME: string = "nothing.sent";

  constructor() {
  }

  /** Sends it to the plugins that listen to it, after the handlers of the current event. */
  emit(): Emitted {
    const values = new PluginValues();
    return values.emit(NothingSent.NAME);
  }
}
