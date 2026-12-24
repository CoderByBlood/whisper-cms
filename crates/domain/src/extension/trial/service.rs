//! What services answer in the tests of a plugin, and the calls that it made
//! (specs/028-outbound-network/contracts/test-file.md).

use std::collections::BTreeMap;

use super::request::near_difference;
use super::{Difference, differs};
use crate::service::{CallFailure, ServiceAnswer, ServiceCall, ServiceHost, ServiceMethod};

/// What a test lets a service do with one call, and what that call must be. Only what is given is compared.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MadeUpAnswer {
    /// The service.
    pub host: ServiceHost,
    /// The method of the call.
    pub method: Option<ServiceMethod>,
    /// Its path, and the query after a `?` if there is one.
    pub path: Option<String>,
    /// The values of these headers of it, by their names in lower case.
    pub headers: BTreeMap<String, String>,
    /// All of its message.
    pub message: Option<Vec<u8>>,
    /// Its note.
    pub note: Option<String>,
    /// What comes of it.
    pub gives: Result<ServiceAnswer, CallFailure>,
}

/// A call to a service that a plugin made in a test.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MadeCall {
    /// The call.
    pub call: ServiceCall,
    /// Whether its handler waited for it.
    pub waited: bool,
    /// What came of it: `answered`, or the name of a failure.
    pub outcome: &'static str,
}

impl MadeUpAnswer {
    /// What of this, the entry `number`, does not hold for `call`, in the order of the fields.
    fn compare(&self, number: usize, call: &ServiceCall) -> Vec<Difference> {
        let field = |name: &str| format!("services.{number}.{name}");
        let method = self.method.map(ServiceMethod::as_str);
        let path = call.path().to_owned();
        let headers = self.headers.iter().filter_map(|(name, expected)| {
            let mut all = call.headers().iter();
            let value = all.find(|(one, _)| one.as_str() == name);
            let value = value.map(|(_, value)| value);
            differs(field(&format!("headers.{name}")), Some(expected), value)
        });
        let texts = [
            ("message", self.message.as_deref(), call.message()),
            (
                "note",
                self.note.as_deref().map(str::as_bytes),
                call.note().as_bytes(),
            ),
        ];
        let texts = texts.into_iter().filter_map(|(name, expected, found)| {
            let expected = expected.filter(|expected| *expected != found)?;
            let (expected, found) = near_difference(expected, found);
            Some(Difference::new(field(name), &expected, &found))
        });
        [
            differs(
                field("method"),
                method.as_ref(),
                Some(&call.method().as_str()),
            ),
            differs(field("path"), self.path.as_ref(), Some(&path)),
        ]
        .into_iter()
        .flatten()
        .chain(headers)
        .chain(texts)
        .collect()
    }
}

/// How the calls that were `made` differ from those that `answers` has: one for each, in order for each
/// service. First what is told of the answers, then the calls that have none.
pub(super) fn compare(answers: &[MadeUpAnswer], made: &[MadeCall]) -> Vec<Difference> {
    let mut rest: Vec<&MadeCall> = made.iter().collect();
    let mut all = Vec::new();
    for (answer, number) in answers.iter().zip(1..) {
        let place = rest
            .iter()
            .position(|one| *one.call.service() == answer.host);
        if let Some(place) = place {
            all.extend(answer.compare(number, &rest.remove(place).call));
        } else {
            let expected = format!("a call of `{}`", answer.host);
            all.push(Difference::new(
                format!("services.{number}"),
                &expected,
                &"none",
            ));
        }
    }
    let without = rest.into_iter().map(|MadeCall { call, .. }| {
        let (method, service, path) = (call.method().as_str(), call.service(), call.path());
        let found = format!("`{method} {service}{path}`, which has none");
        Difference::new("services", &"an entry for each call", &found)
    });
    all.extend(without);
    all
}
