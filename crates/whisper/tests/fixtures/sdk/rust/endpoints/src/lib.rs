//! Answers with every status, type, and header, and to every form of proof. The `AssemblyScript` fixture
//! of the same name does the same (specs/027-plugin-endpoints SC-009).

use whispercms::{Answer, ContentType, EndpointHeader, EndpointRequest, Host};

whispercms::endpoint! {
    /// Answers with a status alone, or leads to another address.
    ///
    /// A manifest has only the first paragraph.
    Status = GET "status" at "status/{code}" {}
}
whispercms::endpoint! { Kinds = GET "kinds" at "kinds/{kind}" {} }
whispercms::endpoint! { Shorts = GET "shorts" at "shorts/{which}" {} }
whispercms::endpoint! { Wrong = GET "wrong" at "wrong/{which}" {} }
whispercms::endpoint! {
    /// Says what it was told.
    Echo = POST "echo" at "echo/{name}/{other}" {
        headers: ["X-Kind", "webhook-id"],
        largest_message: 64,
    }
}
whispercms::endpoint! {
    /// Says which parts of the message are text.
    WhichAreText = POST "which-are-text" at "texts" { largest_message: 1 << 20 }
}
whispercms::endpoint! { Github = POST "github" at "github" { signature: Github("signing") } }
whispercms::endpoint! { Stripe = POST "stripe" at "stripe" { signature: Stripe("signing") } }
whispercms::endpoint! { Shopify = POST "shopify" at "shopify" { signature: Shopify("signing") } }
whispercms::endpoint! { Slack = POST "slack" at "slack" { signature: Slack("signing") } }
whispercms::endpoint! {
    Standard = POST "standard" at "standard" { signature: StandardWebhooks("signing") }
}
whispercms::endpoint! { Token = POST "token" at "token" { token: ("X-Gitlab-Token", "gitlab") } }

/// The segment `name` as a number.
fn number(request: &EndpointRequest, name: &str) -> u16 {
    let text = request.segment(name).unwrap_or("");
    text.parse().unwrap_or(0)
}

fn status(request: &EndpointRequest, _: &impl Host) -> Answer {
    let code = number(request, "code");
    match code {
        303 => Answer::redirect("/about/"),
        301 | 302 => Answer::redirect("/about/").with_status(code),
        _ => Answer::status(code),
    }
}

fn kinds(request: &EndpointRequest, _: &impl Host) -> Answer {
    let kind = number(request, "kind");
    Answer::content(ContentType::ALL[usize::from(kind)], [b'a' + kind as u8; 3])
        .with_status(201)
        .with_header(EndpointHeader::ContentLanguage, "de")
        .with_header(EndpointHeader::RetryAfter, "60")
        .with_header(EndpointHeader::Vary, "X-Kind")
        .with_header(EndpointHeader::RobotsTag, "all")
        .with_header(EndpointHeader::RobotsTag, "noindex, \"a\"")
        .cache_for(kind.into())
}

fn shorts(request: &EndpointRequest, _: &impl Host) -> Answer {
    match request.segment("which") {
        Some("json") => Answer::json("{\"ü\":1}"),
        Some("text") => Answer::text("ü 😀"),
        Some("calendar") => Answer::calendar("BEGIN:VCALENDAR"),
        Some("svg") => Answer::svg("<svg/>"),
        _ => Answer::status(404),
    }
}

fn wrong(request: &EndpointRequest, _: &impl Host) -> Answer {
    match request.segment("which") {
        Some("status") => Answer::status(500),
        Some("redirect") => Answer::redirect("https://example.org/"),
        Some("text") => Answer::content(ContentType::Text, [0xff]),
        _ => panic!("as it was told"),
    }
}

fn echo(request: &EndpointRequest, host: &impl Host) -> Answer {
    let or = |value: Option<&str>| value.unwrap_or("-").to_owned();
    let message = request.message();
    let sum: u32 = message.iter().map(|byte| u32::from(*byte)).sum();
    let _ = host.warning(&request.path);
    let told = [
        request.method.clone(),
        request.path.clone(),
        request.moment[..2].to_owned(),
        or(request.segment("name")),
        or(request.segment("other")),
        or(request.segment("none")),
        or(request.query("a")),
        request.queries("a").join(","),
        or(request.query("none")),
        or(request.header("x-kind")),
        or(request.header("Webhook-Id")),
        or(request.header("x-none")),
        message.len().to_string(),
        sum.to_string(),
        or(request.text()),
    ];
    Answer::text(&told.join("|"))
}

/// Each part is its length in one byte, and as many bytes.
fn which_are_text(request: &EndpointRequest, _: &impl Host) -> Answer {
    let mut rest = request.message();
    let mut said = String::new();
    while let [length, more @ ..] = rest {
        let (part, after) = more.split_at(usize::from(*length));
        let part = EndpointRequest::new().with_message(part);
        said.push(if part.text().is_some() { '1' } else { '0' });
        rest = after;
    }
    Answer::text(&said)
}

fn proven(request: &EndpointRequest, _: &impl Host) -> Answer {
    Answer::text(request.text().unwrap_or("-")).cache_for(60)
}

whispercms::plugin! {
    endpoints: [
        Status => status,
        Kinds => kinds,
        Shorts => shorts,
        Wrong => wrong,
        Echo => echo,
        WhichAreText => which_are_text,
        Github => proven,
        Stripe => proven,
        Shopify => proven,
        Slack => proven,
        Standard => proven,
        Token => proven,
    ],
}
