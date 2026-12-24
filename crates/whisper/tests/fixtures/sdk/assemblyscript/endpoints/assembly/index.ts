// Answers with every status, type, and header, and to every form of proof. The Rust fixture of the same name
// does the same (specs/027-plugin-endpoints SC-009).

import { log } from "@whispercms/sdk";
import { Answer, ContentType, EndpointHeader, EndpointRequest } from "@whispercms/sdk/endpoint";

function or(value: string | null): string {
  return value == null ? "-" : value;
}

// The segment `name` as a number.
function number(request: EndpointRequest, name: string): i32 {
  return <i32>parseInt(or(request.segment(name)));
}

export function status(request: EndpointRequest): Answer {
  const code = number(request, "code");
  if (code == 303) return Answer.redirect("/about/");
  if (code == 301 || code == 302) return Answer.redirect("/about/").withStatus(code);
  return Answer.status(code);
}

export function kinds(request: EndpointRequest): Answer {
  const kind = number(request, "kind");
  return Answer.content(<ContentType>kind, new Uint8Array(3).fill(<u8>(97 + kind)))
    .withStatus(201)
    .withHeader(EndpointHeader.ContentLanguage, "de")
    .withHeader(EndpointHeader.RetryAfter, "60")
    .withHeader(EndpointHeader.Vary, "X-Kind")
    .withHeader(EndpointHeader.RobotsTag, "all")
    .withHeader(EndpointHeader.RobotsTag, "noindex, \"a\"")
    .cacheFor(kind);
}

export function shorts(request: EndpointRequest): Answer {
  const which = or(request.segment("which"));
  if (which == "json") return Answer.json("{\"ü\":1}");
  if (which == "text") return Answer.text("ü 😀");
  if (which == "calendar") return Answer.calendar("BEGIN:VCALENDAR");
  if (which == "svg") return Answer.svg("<svg/>");
  return Answer.status(404);
}

export function wrong(request: EndpointRequest): Answer {
  const which = or(request.segment("which"));
  if (which == "status") return Answer.status(500);
  if (which == "redirect") return Answer.redirect("https://example.org/");
  if (which == "text") return Answer.content(ContentType.Text, new Uint8Array(1).fill(0xff));
  throw new Error("as it was told");
}

export function echo(request: EndpointRequest): Answer {
  const message = request.message;
  let sum = 0;
  for (let index = 0; index < message.length; index++) sum += message[index];
  log.warning(request.path);
  const told: string[] = [
    request.method,
    request.path,
    request.moment.substring(0, 2),
    or(request.segment("name")),
    or(request.segment("other")),
    or(request.segment("none")),
    or(request.query("a")),
    request.queries("a").join(","),
    or(request.query("none")),
    or(request.header("x-kind")),
    or(request.header("Webhook-Id")),
    or(request.header("x-none")),
    message.length.toString(),
    sum.toString(),
    or(request.text()),
  ];
  return Answer.text(told.join("|"));
}

// Each part is its length in one byte, and as many bytes.
export function whichAreText(request: EndpointRequest): Answer {
  const message = request.message;
  // Memory is not freed before the end, so that a text is not made longer one by one.
  const said: string[] = [];
  for (let index = 0; index < message.length;) {
    const length = <i32>message[index++];
    const part = new EndpointRequest();
    part.message = message.subarray(index, index + length);
    said.push(part.text() == null ? "0" : "1");
    index += length;
  }
  return Answer.text(said.join(""));
}

function proven(request: EndpointRequest): Answer {
  return Answer.text(or(request.text())).cacheFor(60);
}

export function github(request: EndpointRequest): Answer {
  return proven(request);
}

export function stripe(request: EndpointRequest): Answer {
  return proven(request);
}

export function shopify(request: EndpointRequest): Answer {
  return proven(request);
}

export function slack(request: EndpointRequest): Answer {
  return proven(request);
}

export function standard(request: EndpointRequest): Answer {
  return proven(request);
}

export function token(request: EndpointRequest): Answer {
  return proven(request);
}
