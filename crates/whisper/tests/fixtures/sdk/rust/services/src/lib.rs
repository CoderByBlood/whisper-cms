//! Calls services in every way, and says what comes of it. The `AssemblyScript` fixture of the same name
//! does the same (specs/028-outbound-network SC-009).

use whispercms::{
    Answer, CallRefusal, EndpointRequest, Host, Outcome, ServiceAnswer, ServiceRequest, WaitError,
};

whispercms::endpoint! { Every = GET "every" at "every" {} }
whispercms::endpoint! { Ask = GET "ask" at "ask/{path}" {} }
whispercms::endpoint! { Refused = GET "refused" at "refused/{which}" {} }

whispercms::service! {
    /// Sends mail.
    ///
    /// A manifest has only the first paragraph.
    Mail = "api.mail.example" { bearer: "mail" }
}
whispercms::service! {
    /// Takes payments.
    Pay = "pay.example:8443" { header: ("X-Api-Key", "pay"), wait: true }
}
whispercms::service! { Printer = "printer.example" { user: ("shop", "printer") } }
whispercms::service! {
    /// Not one of the plugin.
    Spam = "spam.example" {}
}

/// What the host said of a call.
fn said(result: Result<(), CallRefusal>) -> String {
    result.map_or_else(|refusal| refusal.name().to_owned(), |()| "none".to_owned())
}

/// What a service answered.
fn told(answer: &ServiceAnswer) -> String {
    let header = |name| answer.header(name).unwrap_or("-");
    let sum: u32 = answer.content().iter().map(|byte| u32::from(*byte)).sum();
    format!(
        "{}|{}|{}|{sum}|{}",
        answer.status(),
        header("X-Kind"),
        header("x-none"),
        answer.text().unwrap_or("-")
    )
}

fn every(_: &EndpointRequest, host: &impl Host) -> Answer {
    let results = [
        host.call(&Mail, ServiceRequest::get("/get?a=%20&b=\"").header("X-Kind", "ä")),
        host.call(&Mail, ServiceRequest::get("/get?a=%20&b=\"").header("X-Kind", "a \"b\"")),
        host.call(&Mail, ServiceRequest::head("/head").note("a \"note\", ü 😀")),
        host.call(&Mail, ServiceRequest::post("/post").json("{\"ü\":1}").repeat().seconds(10)),
        host.call(&Mail, ServiceRequest::put("/put").text("ü 😀").seconds(30)),
        host.call(&Mail, ServiceRequest::patch("/patch").form([("a b", "ü&=/~"), ("c", "aZ09*-._")])),
        host.call(&Printer, ServiceRequest::delete("/delete").header("X-A", "1").header("x-a", "2")),
        host.call(
            &Printer,
            ServiceRequest::post("/bytes").header("Content-Type", "image/png").bytes([0, 0xff, 7]),
        ),
        host.call(&Pay, ServiceRequest::get("/")),
    ];
    Answer::text(&results.map(said).join(","))
}

fn ask(request: &EndpointRequest, host: &impl Host) -> Answer {
    let path = format!("/{}", request.segment("path").unwrap_or(""));
    let all = [(); 2].map(|()| match host.wait(&Pay, ServiceRequest::get(path.as_str())) {
        Ok(answer) => told(&answer),
        Err(WaitError::Refused(refusal)) => format!("refused: {}", refusal.name()),
        Err(WaitError::Failed(failure)) => format!("failed: {failure}"),
    });
    Answer::text(&all.join("\n"))
}

fn refused(request: &EndpointRequest, host: &impl Host) -> Answer {
    let get = || ServiceRequest::get("/");
    let all = match request.segment("which").unwrap_or("") {
        "path" => vec![host.call(&Mail, ServiceRequest::get("away"))],
        "header" => vec![host.call(&Mail, get().header("Host", "other.example"))],
        "key" => vec![host.call(&Mail, get().header("Authorization", "mine"))],
        "message" => vec![host.call(&Mail, get().bytes([1]))],
        "large" => vec![
            host.call(&Mail, ServiceRequest::post("/large").bytes(vec![b'a'; (1 << 20) + 1])),
            host.call(&Mail, get().note("a".repeat(4_097))),
            host.call(&Mail, ServiceRequest::get(format!("/{}", "a".repeat(8_192)))),
        ],
        "seconds" => vec![host.call(&Mail, get().seconds(31))],
        "service" => vec![host.call(&Spam, get())],
        "room" => (0..17).map(|_| host.call(&Mail, get())).collect(),
        _ => Vec::new(),
    };
    Answer::text(&all.into_iter().map(said).collect::<Vec<_>>().join(","))
}

fn answered(outcome: &Outcome, host: &impl Host) {
    let from = [
        outcome.is_from(&Mail),
        outcome.is_from(&Pay),
        outcome.is_from(&Printer),
        outcome.is_from(&Spam),
    ];
    let from = from.map(|yes| if yes { "1" } else { "0" }).concat();
    let what = match outcome.result() {
        Ok(answer) => told(answer),
        Err(failure) => failure.name().to_owned(),
    };
    let _ = host.warning(&format!("{from}|{}|{what}", outcome.note()));
    // One call follows from each that says so.
    if outcome.note() == "again" {
        let next = host.call(&Mail, ServiceRequest::get("/next").note("again"));
        let _ = host.warning(&said(next));
    }
}

fn on_start(host: &impl Host) {
    let _ = host.warning(&said(host.call(&Mail, ServiceRequest::get("/"))));
}

whispercms::plugin! {
    start: on_start,
    endpoints: [Every => every, Ask => ask, Refused => refused],
    services: [Mail, Pay, Printer] => answered,
}
