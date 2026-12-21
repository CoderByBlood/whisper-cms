# Contract: The AssemblyScript SDK

The package `@whispercms/sdk`, from the repository's root `package.json`. Its sources are in `sdk/assemblyscript/assembly/`. It is
used with AssemblyScript `0.28.x`, which the author's project installs. Every export has a TSDoc comment.

```json
{
  "name": "hello",
  "version": "0.1.0",
  "description": "Says hello.",
  "license": "Apache-2.0",
  "whispercms": { "id": "acme/hello", "name": "Hello", "optional": [] },
  "devDependencies": {
    "@whispercms/sdk": "git+https://github.com/CoderByBlood/whisper-cms.git#v0.1.0",
    "assemblyscript": "0.28.21"
  }
}
```

## Exports of `@whispercms/sdk`

| Export | Contract |
|--------|----------|
| `HOST_INTERFACE: string` | `"^0.3"`, equal to `"whispercms": {"hostInterface"}` in the SDK's `package.json` |
| `class RequestReceived`, `ContentResolved`, `ResponseAnswering`, `ResponseSent`, `SystemStarted`, `SystemStopping` | the data of each event (data-model.md), with `cut: string[]` and `wasCut(name: string): bool` |
| `class RequestHeaders`, `ResponseHeaders` | a `string \| null` per header that the host passes |
| `enum Level { Debug, Info, Warning, Error }` | the levels |
| `enum Logged { Written, Denied, OverLimit }` | the results of writing a line |
| `namespace log`: `debug`, `info`, `warning`, `error(text: string): Logged`; `write(level: Level, text: string): Logged` | the command `whispercms:log.write` |
| `namespace events`: `read<E>(): E \| null`, `lastError: string \| null` | the command `whispercms:events.read`. `lastError` is `"out of phase"` or what was malformed |

The module `@whispercms/sdk/entry` is for the generated entry only:

- `class Handlers`, with a nullable function field per event and `start`;
- `dispatch(event: i32, length: i32, handlers: Handlers): void`;
- `abort(message, file, line, column)`;
- `ENTRY_VERSION = 1`.

`whisper` refuses an SDK whose `ENTRY_VERSION`, given in its `package.json`, it does not know.

## The author's entry file

`assembly/index.ts` exports a handler for each event it handles, and optionally `start`, and nothing else (research R5):

```ts
import { RequestReceived, log } from "@whispercms/sdk";

export function requestReceived(request: RequestReceived): void {
  log.info(request.path);
}
```

**What a module built by `whisper extension build` guarantees**:

- It has no start section.
- It imports only the host interface's functions: `log.write` always, and `events.read` when it handles an event.
- It exports `memory`, `whispercms_event` when it handles an event, and `whispercms_start` when `start` is exported.
- A `throw`, a failed `assert`, or any other abort writes its message at the error level and traps (research R9).

**Errors the build reports, each naming the function**:

| Mistake | Error |
|---------|-------|
| An export with another name | `whisper` refuses it |
| A wrong data type | TS2322 |
| Two handlers for one event | TS2300 |
| Top-level code that calls the host | refused (research R6) |
