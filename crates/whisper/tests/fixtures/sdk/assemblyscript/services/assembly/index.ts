// Calls services in every way, and says what comes of it. The Rust fixture of the same name does the same
// (specs/028-outbound-network SC-009).

import { log } from "@whispercms/sdk";
import { Answer, EndpointRequest } from "@whispercms/sdk/endpoint";
import {
  CallFailure,
  CallRefusal,
  Outcome,
  ServiceAnswer,
  ServiceRequest,
  Waited,
  call,
  failureName,
  refusalName,
  wait,
} from "@whispercms/sdk/service";

const MAIL = "api.mail.example";
const PAY = "pay.example:8443";
const PRINTER = "printer.example";
// Not one of the plugin.
const SPAM = "spam.example";

function or(value: string | null): string {
  return value == null ? "-" : value;
}

// What a service answered.
function told(answer: ServiceAnswer): string {
  let sum = 0;
  for (let index = 0; index < answer.content.length; index++) sum += answer.content[index];
  return [
    answer.status.toString(),
    or(answer.header("X-Kind")),
    or(answer.header("x-none")),
    sum.toString(),
    or(answer.text()),
  ].join("|");
}

// What came of a call that was waited for.
function became(waited: Waited): string {
  const answer = waited.answer;
  if (answer != null) return told(answer);
  if (waited.failure == CallFailure.None) return "refused: " + refusalName(waited.refusal);
  return "failed: " + failureName(waited.failure);
}

// `length` times the letter a.
function many(length: i32): string {
  return "a".repeat(length);
}

function join(results: CallRefusal[]): Answer {
  return Answer.text(results.map<string>((one: CallRefusal): string => refusalName(one)).join(","));
}

export function every(request: EndpointRequest): Answer {
  const bytes = new Uint8Array(3);
  bytes[1] = 0xff;
  bytes[2] = 7;
  return join([
    call(MAIL, ServiceRequest.get("/get?a=%20&b=\"").header("X-Kind", "ä")),
    call(MAIL, ServiceRequest.get("/get?a=%20&b=\"").header("X-Kind", "a \"b\"")),
    call(MAIL, ServiceRequest.head("/head").note("a \"note\", ü 😀")),
    call(MAIL, ServiceRequest.post("/post").json("{\"ü\":1}").repeat().seconds(10)),
    call(MAIL, ServiceRequest.put("/put").text("ü 😀").seconds(30)),
    call(MAIL, ServiceRequest.patch("/patch").form(["a b", "ü&=/~", "c", "aZ09*-._"])),
    call(PRINTER, ServiceRequest.delete("/delete").header("X-A", "1").header("x-a", "2")),
    call(PRINTER, ServiceRequest.post("/bytes").header("Content-Type", "image/png").bytes(bytes)),
    call(PAY, ServiceRequest.get("/")),
  ]);
}

export function ask(request: EndpointRequest): Answer {
  const path = "/" + or(request.segment("path"));
  const all: string[] = [];
  for (let index = 0; index < 2; index++) {
    all.push(became(wait(PAY, ServiceRequest.get(path))));
  }
  return Answer.text(all.join("\n"));
}

export function refused(request: EndpointRequest): Answer {
  const which = or(request.segment("which"));
  const get = ServiceRequest.get("/");
  if (which == "path") return join([call(MAIL, ServiceRequest.get("away"))]);
  if (which == "header") return join([call(MAIL, get.header("Host", "other.example"))]);
  if (which == "key") return join([call(MAIL, get.header("Authorization", "mine"))]);
  if (which == "message") return join([call(MAIL, get.bytes(new Uint8Array(1).fill(1)))]);
  if (which == "large") {
    const large = new Uint8Array((1 << 20) + 1).fill(0x61);
    return join([
      call(MAIL, ServiceRequest.post("/large").bytes(large)),
      call(MAIL, get.note(many(4097))),
      call(MAIL, ServiceRequest.get("/" + many(8192))),
    ]);
  }
  if (which == "seconds") return join([call(MAIL, get.seconds(31))]);
  if (which == "service") return join([call(SPAM, get)]);
  const all: CallRefusal[] = [];
  if (which == "room") for (let index = 0; index < 17; index++) all.push(call(MAIL, get));
  return join(all);
}

export function onOutcome(outcome: Outcome): void {
  const services = [MAIL, PAY, PRINTER, SPAM];
  let from = "";
  for (let index = 0; index < services.length; index++) {
    from += outcome.isFrom(services[index]) ? "1" : "0";
  }
  const answer = outcome.answer;
  const what = answer == null ? failureName(outcome.failure) : told(answer);
  log.warning(from + "|" + outcome.note + "|" + what);
  // One call follows from each that says so.
  if (outcome.note == "again") {
    log.warning(refusalName(call(MAIL, ServiceRequest.get("/next").note("again"))));
  }
}

export function start(): void {
  log.warning(refusalName(call(MAIL, ServiceRequest.get("/"))));
}
