/**
 * The two functions of host interface 0.3.0 that a plugin imports (docs/extensions.md,
 * *Functions*). Only the SDK calls them.
 */

/**
 * `whispercms:log.write`: writes the UTF-8 line of `length` bytes at `address` at `level`, and
 * returns 0 when it was taken, 1 when the site does not grant `log`, and 2 when the invocation
 * wrote as many lines as it may.
 */
// @ts-ignore: decorator
@external("whispercms:log", "write")
export declare function write(level: i32, address: usize, length: i32): i32;

/**
 * `whispercms:events.read`: copies the event's data to `address` when `capacity` is enough, and
 * returns its length either way; -1 when there is no event to read.
 */
// @ts-ignore: decorator
@external("whispercms:events", "read")
export declare function read(address: usize, capacity: i32): i32;
