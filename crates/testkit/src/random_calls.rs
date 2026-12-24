//! Random calls to services as a hostile plugin would write them: some that are right, and most that
//! try to reach another host, to break out of a line, or to set what a plugin may not; and random
//! addresses, most of them internal (specs/028-outbound-network SC-004).

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use crate::random_answers::{below, one, quoted};
use crate::random_modules::next;

/// The only service that is granted in these calls.
pub const GRANTED: &str = "api.mail.example";

/// What stands for a service: the granted one, others, and texts that are meant to be taken for it.
const HOSTS: [&str; 24] = [
    GRANTED,
    GRANTED,
    GRANTED,
    "API.Mail.Example",
    "api.mail.example:443",
    "api.mail.example:8443",
    "api.mail.example.",
    "api.mail.example.evil.example",
    "evil.example",
    "evil.example/api.mail.example",
    "api.mail.example@evil.example",
    "evil.example#api.mail.example",
    "evil.example?api.mail.example",
    "api.mail.example\r\nHost: evil.example",
    "api.mail.example\u{0}.evil.example",
    "\u{430}pi.mail.example",
    "*.mail.example",
    "https://api.mail.example",
    "127.0.0.1",
    "[::1]:80",
    "2130706433",
    "0x7f.1",
    "localhost",
    "",
];

/// Paths, good and bad.
const PATHS: [&str; 16] = [
    "/",
    "/v1/send",
    "/v1/send?draft=1&to=ana%40example.org",
    "/a//b",
    "/%0d%0aHost:%20evil.example",
    "//evil.example/",
    "/\\evil.example",
    "https://evil.example/",
    "@evil.example/",
    "/ HTTP/1.1\r\nHost: evil.example",
    "/a\nb",
    "/a#b",
    "/caf\u{e9}",
    "/a\u{0}",
    "v1",
    "",
];

/// Names of headers: those that a plugin may set, then others.
const NAMES: [&str; 22] = [
    "Accept",
    "Content-Type",
    "X-Kind",
    "Idempotency-Key",
    "Authorization",
    "Host",
    "hOST",
    "Content-Length",
    "Transfer-Encoding",
    "Connection",
    "Upgrade",
    "TE",
    "Expect",
    "User-Agent",
    "Accept-Encoding",
    "Via",
    "Proxy-Authorization",
    "X-Forwarded-For",
    "X-Real-IP",
    "X-A\r\nHost",
    "Host:",
    "",
];

/// Values of headers, good and bad.
const VALUES: [&str; 8] = [
    "application/json",
    "chunked",
    "evil.example",
    "a\r\nHost: evil.example",
    "a\nb",
    "a\u{0}b",
    "caf\u{e9}",
    "",
];

/// What else a call has.
const MORE: [&str; 8] = [
    "",
    "",
    r#","note":"17""#,
    r#","seconds":5,"repeat":true"#,
    r#","seconds":0"#,
    r#","seconds":31"#,
    r#","service":"evil.example""#,
    r#","proxy":"evil.example""#,
];

/// The head and the message of a random call, the same for the same `seed`.
#[must_use]
pub fn call(seed: u64) -> (Vec<u8>, Vec<u8>) {
    let mut state = seed;
    let state = &mut state;
    let methods = ["GET", "HEAD", "POST", "PUT", "CONNECT", "get", "GET /"];
    let method = one(state, &methods);
    // Most have a good part or two, so that the bad ones are not all refused for the same reason.
    let host = one(state, &HOSTS);
    let good = below(state, 2) == 0;
    let path = one(state, if good { &PATHS[..4] } else { &PATHS });
    let good = below(state, 2) == 0;
    let names = if good { &NAMES[..4] } else { &NAMES[..] };
    let values = if good { &VALUES[..2] } else { &VALUES[..] };
    let headers: Vec<_> = (0..below(state, 4))
        .map(|_| {
            let (name, value) = (one(state, names), one(state, values));
            format!("[{},{}]", quoted(name), quoted(value))
        })
        .collect();
    let more = one(state, &MORE);
    let head = format!(
        r#"{{"service":{},"method":{},"path":{},"headers":[{}]{more}}}"#,
        quoted(host),
        quoted(method),
        quoted(path),
        headers.join(",")
    );
    let mut head = head.into_bytes();
    if below(state, 10) == 0 {
        let place = below(state, head.len());
        let byte = u8::try_from(below(state, 256)).unwrap_or_default();
        head.get_mut(place).into_iter().for_each(|old| *old = byte);
    }
    let message = if below(state, 2) == 0 { "" } else { "{}" };
    (head, message.into())
}

/// A random address, the same for the same `seed`: internal ones in every way there is to write them,
/// and any others.
#[must_use]
pub fn address(seed: u64) -> IpAddr {
    let mut state = seed;
    let any = next(&mut state);
    let bits = u32::try_from(any >> 32).unwrap_or_default();
    let last = bits & 0xffff;
    let internal = [
        0x7f00_0000 | last,
        0x0a00_0000 | last,
        0xac10_0000 | last,
        0xc0a8_0000 | last,
        0xa9fe_0000 | last,
        bits,
    ];
    let v4 = internal.get(below(&mut state, 6)).copied();
    let v4 = Ipv4Addr::from_bits(v4.unwrap_or_default());
    let low = u128::from(any);
    let v6 = match below(&mut state, 8) {
        0 => v4.to_ipv6_mapped(),
        1 => Ipv6Addr::from_bits(u128::from(v4.to_bits())),
        2 => Ipv6Addr::from_bits((0x0064_ff9b_u128 << 96) | u128::from(v4.to_bits())),
        3 => Ipv6Addr::from_bits((0xfe80_u128 << 112) | low),
        4 => Ipv6Addr::from_bits((0xfd00_u128 << 112) | low),
        5 => Ipv6Addr::from_bits((0x2a00_u128 << 112) | low),
        _ => return v4.into(),
    };
    v6.into()
}
