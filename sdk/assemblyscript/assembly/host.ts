/**
 * The functions of host interface 0.3.4 that a plugin or a theme imports (docs/guide/extensions.md,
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

/**
 * `whispercms:response.propose`: proposes what the JSON of `length` bytes at `address` says, and
 * returns a `Proposed`.
 */
// @ts-ignore: decorator
@external("whispercms:response", "propose")
export declare function responsePropose(address: usize, length: i32): i32;

/** `whispercms:script.propose`: does so with a script. */
// @ts-ignore: decorator
@external("whispercms:script", "propose")
export declare function scriptPropose(address: usize, length: i32): i32;

/**
 * `whispercms:plugin-events.emit`: sends the event of the JSON of `length` bytes at `address` to the
 * plugins that listen to it, and returns an `Emitted`.
 */
// @ts-ignore: decorator
@external("whispercms:plugin-events", "emit")
export declare function pluginEventsEmit(address: usize, length: i32): i32;

/**
 * `whispercms:endpoint.request`: copies the data of the request to an endpoint to `address` when `capacity`
 * is enough, and returns its length either way; -1 when no endpoint is asked.
 */
// @ts-ignore: decorator
@external("whispercms:endpoint", "request")
export declare function endpointRequest(address: usize, capacity: i32): i32;

/** `whispercms:endpoint.message`: does so with the message that came with it. */
// @ts-ignore: decorator
@external("whispercms:endpoint", "message")
export declare function endpointMessage(address: usize, capacity: i32): i32;

/**
 * `whispercms:endpoint.answer`: answers with the JSON of `headLength` bytes at `head` and the `length` bytes
 * at `content`; 0 when it was taken, -1 when no endpoint is asked, and -2 when the site does not grant
 * `serve-endpoints`. The last answer counts.
 */
// @ts-ignore: decorator
@external("whispercms:endpoint", "answer")
export declare function endpointAnswer(head: usize, headLength: i32, content: usize, length: i32): i32;

/**
 * `whispercms:theme.request`: copies the data of the request to `address` when `capacity` is enough,
 * and returns its length either way; -1 when no route is answered.
 */
// @ts-ignore: decorator
@external("whispercms:theme", "request")
export declare function themeRequest(address: usize, capacity: i32): i32;

/** `whispercms:theme.found`: does so with what was found at the address. */
// @ts-ignore: decorator
@external("whispercms:theme", "found")
export declare function themeFound(address: usize, capacity: i32): i32;

/**
 * `whispercms:theme.asset`: does so with the address of the asset whose name has `length` bytes at
 * `name`; -3 when there is none.
 */
// @ts-ignore: decorator
@external("whispercms:theme", "asset")
export declare function themeAsset(name: usize, length: i32, address: usize, capacity: i32): i32;

/** `whispercms:theme.answer`: takes the answer of `length` bytes at `address`; the last one counts. */
// @ts-ignore: decorator
@external("whispercms:theme", "answer")
export declare function themeAnswer(address: usize, length: i32): i32;

/**
 * `whispercms:content.find`: asks the lookup of `length` bytes at `address`, and returns the length of
 * what it gives; -2 when the site does not grant `read-content`, and -3 after too many.
 */
// @ts-ignore: decorator
@external("whispercms:content", "find")
export declare function contentFind(address: usize, length: i32): i32;

/** `whispercms:content.read`: copies what the last lookup gave to `address`, when it fits. */
// @ts-ignore: decorator
@external("whispercms:content", "read")
export declare function contentRead(address: usize, capacity: i32): i32;
