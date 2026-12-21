/**
 * The WhisperCMS extension SDK for AssemblyScript: the typed events and commands of host interface
 * 0.3.0 (specs/024-extension-sdk/contracts/sdk-assemblyscript.md).
 *
 * A plugin's `assembly/index.ts` exports a function for each event that it handles, named after
 * it: `requestReceived`, `contentResolved`, `responseAnswering`, `responseSent`, `systemStarted`,
 * `systemStopping`; and `start`, if it has one. `whisper extension build` does the rest.
 */

/** The versions of the host interface that this SDK works with. */
export const HOST_INTERFACE: string = "^0.3";

export { Level, Logged, log } from "./log";
export {
  ContentResolved,
  RequestHeaders,
  RequestReceived,
  ResponseAnswering,
  ResponseHeaders,
  ResponseSent,
  SystemStarted,
  SystemStopping,
  events,
} from "./events";
