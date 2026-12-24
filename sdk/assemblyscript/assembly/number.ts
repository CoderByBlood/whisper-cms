/**
 * Reading decimals exactly: the number that is nearest to what is written, where `parseFloat` may give one
 * beside it (specs/081-plugin-events research R9).
 */

/** The most digits that a number of 64 bits holds exactly, whatever they are. */
const EXACT_DIGITS: i32 = 15;

/** The powers of ten that a number of 64 bits holds exactly. */
const EXACT_POWERS: StaticArray<f64> = [
  1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16, 1e17, 1e18,
  1e19, 1e20, 1e21, 1e22,
];

/** The bits of a number after those of its exponent. */
const FRACTION: u64 = 0x000fffffffffffff;

/** The bit that every number has that is not next to 0, and is not written. */
const HIDDEN: u64 = 0x0010000000000000;

/** The bits of infinity. */
const INFINITE: u64 = 0x7ff0000000000000;

/** A whole number of any size, as digits of 32 bits, the lowest first, without zeros at the end. */
class Whole {
  /** The digits. */
  digits: u32[] = [];

  /** Multiplies it with `factor`, and adds `more`. */
  grow(factor: u32, more: u32): void {
    let carry: u64 = more;
    for (let index = 0; index < this.digits.length; index++) {
      carry += <u64>this.digits[index] * factor;
      this.digits[index] = <u32>carry;
      carry >>= 32;
    }
    if (carry != 0) this.digits.push(<u32>carry);
  }

  /** Multiplies it with 5 to the power of `power`. */
  fives(power: i32): void {
    // 5 to the power of 13 is the last that fits a digit.
    for (; power >= 13; power -= 13) this.grow(1220703125, 0);
    for (; power > 0; power--) this.grow(5, 0);
  }

  /** Multiplies it with 2 to the power of `power`. */
  twos(power: i32): void {
    if (this.digits.length == 0) return;
    this.grow(<u32>1 << (power & 31), 0);
    for (let left = power >> 5; left > 0; left--) this.digits.unshift(0);
  }

  /** -1, 0, or 1, as it is less than, equal to, or more than `other`. */
  against(other: Whole): i32 {
    const length = this.digits.length;
    if (length != other.digits.length) return length < other.digits.length ? -1 : 1;
    for (let index = length - 1; index >= 0; index--) {
      const mine = this.digits[index];
      const theirs = other.digits[index];
      if (mine != theirs) return mine < theirs ? -1 : 1;
    }
    return 0;
  }
}

/** How `digits` times 10 to the power of `ten` compares with `whole` times 2 to the power of `two`. */
function compared(digits: string, ten: i32, whole: u64, two: i32): i32 {
  const mine = new Whole();
  for (let index = 0; index < digits.length; index++) mine.grow(10, digits.charCodeAt(index) - 0x30);
  const theirs = new Whole();
  theirs.grow(0, <u32>(whole >> 32));
  theirs.twos(32);
  const low = new Whole();
  low.grow(0, <u32>whole);
  if (theirs.digits.length == 0) theirs.digits = low.digits;
  else if (low.digits.length > 0) theirs.digits[0] = low.digits[0];
  if (ten > 0) mine.fives(ten);
  else theirs.fives(-ten);
  // What is left of ten to a power is two to that power.
  if (ten > two) mine.twos(ten - two);
  else theirs.twos(two - ten);
  return mine.against(theirs);
}

/**
 * Whether `digits` times 10 to the power of `ten` is nearer to a number after the one with these `bits`
 * than to that: above the middle between it and the next, or in the middle, and the next is even.
 */
function after(digits: string, ten: i32, bits: u64): bool {
  if (bits >= INFINITE) return false;
  const small = bits <= FRACTION;
  const whole = small ? bits : (bits & FRACTION) | HIDDEN;
  const two = small ? -1074 : <i32>(bits >> 52) - 1075;
  const middle = compared(digits, ten, whole * 2 + 1, two - 1);
  return middle > 0 || (middle == 0 && (whole & 1) != 0);
}

/** The number that is nearest to `digits` times 10 to the power of `ten`; the even one of two. */
function nearest(digits: string, ten: i32): f64 {
  // The guess is one beside it at most, but for numbers next to 0, where it can be far away.
  const guess = reinterpret<u64>(min(parseFloat(digits + "e" + ten.toString()), f64.MAX_VALUE));
  let from: u64 = 0;
  let to = INFINITE;
  let step: u64 = 1;
  if (after(digits, ten, guess)) {
    from = guess + 1;
    while (from + step < to) {
      if (!after(digits, ten, from + step)) to = from + step;
      else {
        from += step + 1;
        step *= 2;
      }
    }
  } else {
    to = guess;
    while (to >= step) {
      if (after(digits, ten, to - step)) {
        from = to - step + 1;
        break;
      }
      to -= step;
      step *= 2;
    }
  }
  // It is one from `from` to `to`.
  while (from < to) {
    const middle = from + (to - from) / 2;
    if (after(digits, ten, middle)) from = middle + 1;
    else to = middle;
  }
  return reinterpret<f64>(from);
}

/** The number that `text`, a number of JSON, is nearest to. */
export function decimal(text: string): f64 {
  const negative = text.startsWith("-");
  let digits = "";
  let ten = 0;
  let fraction = false;
  let index = negative ? 1 : 0;
  for (; index < text.length; index++) {
    const unit = text.charCodeAt(index);
    if (unit == 0x2e) fraction = true;
    else if (unit < 0x30 || unit > 0x39) break;
    else {
      if (digits.length > 0 || unit != 0x30) digits += String.fromCharCode(unit);
      if (fraction) ten--;
    }
  }
  if (index < text.length) {
    const power = parseInt(text.substring(index + 1));
    ten += <i32>max(-100000.0, min(100000.0, power));
  }
  let value = 0.0;
  const size = digits.length + ten;
  if (digits.length == 0 || size < -330) value = 0.0;
  else if (size > 310) value = Infinity;
  else if (digits.length <= EXACT_DIGITS && abs(ten) <= 22) {
    const whole = <f64>U64.parseInt(digits);
    value = ten < 0 ? whole / EXACT_POWERS[-ten] : whole * EXACT_POWERS[ten];
  } else {
    value = nearest(digits, ten);
  }
  return negative ? -value : value;
}
