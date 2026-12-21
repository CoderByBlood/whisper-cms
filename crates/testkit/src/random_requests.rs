//! Random visitor requests that carry cookies, credentials, and addresses, to show that none of
//! them reaches an extension (specs/022-event-bus-phases SC-005).

use domain::extension::REQUEST_HEADERS;

use crate::random_modules::next;

/// The headers that carry a cookie, a credential, or the visitor's address. An event never
/// passes them.
pub const FORBIDDEN_HEADERS: [&str; 14] = [
    "authorization",
    "cf-connecting-ip",
    "cookie",
    "forwarded",
    "proxy-authorization",
    "true-client-ip",
    "via",
    "x-api-key",
    "x-auth-token",
    "x-client-ip",
    "x-csrf-token",
    "x-forwarded-for",
    "x-real-ip",
    "x-session",
];

/// A random request, and what must never be passed of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RandomRequest {
    /// `GET` or `HEAD`.
    pub method: &'static str,
    /// Its path, of letters.
    pub path: String,
    /// Its query, of letters, if it has one.
    pub query: Option<String>,
    /// Its headers, in the order they came, some of [`REQUEST_HEADERS`] with values of letters,
    /// and forbidden or unknown ones in any case of their names.
    pub headers: Vec<(String, Vec<u8>)>,
    /// The values of the forbidden and unknown headers: cookies, credentials, and addresses, each
    /// with digits, which no other part of the request has.
    pub secrets: Vec<String>,
}

impl RandomRequest {
    /// Its headers as an event is made of them.
    #[must_use]
    pub fn headers(&self) -> Vec<(&str, &[u8])> {
        let headers = self.headers.iter();
        headers
            .map(|(name, value)| (name.as_str(), value.as_slice()))
            .collect()
    }

    /// The names of its headers that must never be passed, in lower case.
    #[must_use]
    pub fn forbidden(&self) -> Vec<String> {
        let names = self
            .headers
            .iter()
            .map(|(name, _)| name.to_ascii_lowercase());
        names
            .filter(|name| !REQUEST_HEADERS.contains(&name.as_str()))
            .collect()
    }
}

/// The random request of `seed`, always the same for the same seed.
#[must_use]
pub fn request(seed: u64) -> RandomRequest {
    let mut random = Random(seed);
    let method = if random.below(2) == 0 { "GET" } else { "HEAD" };
    let path = format!("/{}", random.letters(12));
    let query = (random.below(2) == 0).then(|| random.letters(8));
    let mut headers = Vec::new();
    let mut secrets = Vec::new();
    for name in REQUEST_HEADERS {
        if random.below(2) == 0 {
            let value = random.letters(16).into_bytes();
            headers.push((random.cased(name), value));
        }
    }
    for at in 0..=random.below(4) {
        let name = if random.below(4) == 0 {
            random.unknown()
        } else {
            let forbidden = FORBIDDEN_HEADERS.get(random.below(FORBIDDEN_HEADERS.len()));
            random.cased(forbidden.copied().unwrap_or("cookie"))
        };
        let secret = random.secret(seed, at);
        let place = random.below(headers.len() + 1);
        headers.insert(place, (name, secret.clone().into_bytes()));
        secrets.push(secret);
    }
    RandomRequest {
        method,
        path,
        query,
        headers,
        secrets,
    }
}

/// A source of random choices.
struct Random(u64);

impl Random {
    /// A number below `count`, which is more than zero.
    fn below(&mut self, count: usize) -> usize {
        let count = u64::try_from(count).unwrap_or(u64::MAX);
        usize::try_from(next(&mut self.0) % count).unwrap_or_default()
    }

    /// `count` lowercase letters.
    fn letters(&mut self, count: usize) -> String {
        (0..count)
            .map(|_| char::from(b'a' + u8::try_from(self.below(26)).unwrap_or_default()))
            .collect()
    }

    /// `name` with each letter in either case.
    fn cased(&mut self, name: &str) -> String {
        name.chars()
            .map(|one| {
                if self.below(2) == 0 {
                    one.to_ascii_uppercase()
                } else {
                    one
                }
            })
            .collect()
    }

    /// A header name that no event passes.
    fn unknown(&mut self) -> String {
        let name = format!("x-{}", self.letters(6));
        self.cased(&name)
    }

    /// A cookie, a credential, or an address, told apart by `seed` and `at`.
    fn secret(&mut self, seed: u64, at: usize) -> String {
        let (one, two) = (self.below(256), self.below(65_536));
        match self.below(4) {
            0 => format!("session=s{seed}n{at}; theme=dark"),
            1 => format!("Bearer t{seed}n{at}"),
            2 => format!("203.0.{one}.{}", (seed + at as u64) % 256),
            _ => format!("2001:db8::{two:x}:{seed:x}:{at}"),
        }
    }
}
