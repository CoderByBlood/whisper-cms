// Logs one value of each event of a request and of the system, and what the host cut of it.

import {
  ContentResolved,
  RequestReceived,
  ResponseAnswering,
  ResponseSent,
  SystemStarted,
  SystemStopping,
  log,
} from "@whispercms/sdk";

function say(event: string, value: string, cut: string[]): void {
  log.info(event + " " + value + " cut=[" + cut.join(",") + "]");
}

export function requestReceived(event: RequestReceived): void {
  say("request.received", event.path, event.cut);
}

export function contentResolved(event: ContentResolved): void {
  say("content.resolved", event.address, event.cut);
}

export function responseAnswering(event: ResponseAnswering): void {
  say("response.answering", event.status.toString(), event.cut);
}

export function responseSent(event: ResponseSent): void {
  say("response.sent", event.status.toString(), event.cut);
}

export function systemStarted(event: SystemStarted): void {
  say("system.started", event.commit, event.cut);
}

export function systemStopping(event: SystemStopping): void {
  say("system.stopping", event.commit, event.cut);
}
