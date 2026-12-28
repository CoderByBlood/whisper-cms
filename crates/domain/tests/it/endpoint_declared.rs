//! Contract tests of what plugins declare of their endpoints (specs/027-plugin-endpoints
//! data-model.md `Endpoint`, `Endpoints`, `ProofNeed`; contracts/configuration.md).

use std::collections::BTreeMap;

use domain::configuration::InvalidValue;
use domain::endpoint::{
    Conflict, Endpoint, EndpointChange, EndpointField, EndpointMethod, EndpointName, EndpointPath,
    EndpointProblem, Endpoints, HeaderName, MessageLimit, SeenHeader, WrittenEndpoint,
    WrittenProof,
};
use domain::extension::ShownText;
use domain::policy::ExtensionId;
use domain::proof::{Form, ProofKind, SecretLabel};

const POST: WrittenEndpoint<'_> = WrittenEndpoint {
    method: Some("POST"),
    path: Some("orders/{number}/paid"),
    description: None,
    headers: Vec::new(),
    largest_message: None,
    proof: None,
};

const SIGNED: WrittenProof<'_> = WrittenProof {
    signature: Some("stripe"),
    token: None,
    secret: Some("signing"),
};

/// Where the problems of an endpoint are.
fn problems(written: &WrittenEndpoint<'_>) -> Vec<&'static str> {
    let problems = Endpoint::read(written).err().unwrap_or_default();
    problems.iter().map(|one| one.at.as_str()).collect()
}

/// Endpoints with these names, methods, and paths.
fn endpoints(all: &[(&str, &str, &str)]) -> Result<Endpoints, Vec<Conflict>> {
    let read = |(name, method, path): &(&str, &str, &str)| {
        let written = WrittenEndpoint {
            method: Some(method),
            path: Some(path),
            ..WrittenEndpoint::default()
        };
        Some((
            EndpointName::new(name).ok()?,
            Endpoint::read(&written).ok()?,
        ))
    };
    Endpoints::new(all.iter().filter_map(read).collect())
}

#[test]
fn names_have_letters_digits_and_hyphens() {
    let longest = "a".repeat(32);
    let too_long = InvalidValue::TooLong { max: 32, found: 33 };
    for good in ["a", "order-paid", "a--1", &longest] {
        assert_eq!(EndpointName::new(good).unwrap().to_string(), good);
        assert_eq!(EndpointName::new(good).unwrap().as_str(), good);
        assert_eq!(SecretLabel::new(good).unwrap().to_string(), good);
        assert_eq!(SecretLabel::new(good).unwrap().as_str(), good);
    }
    for bad in ["", "A", "1a", "-a", "a-", "a_b", "a.b", "a b", "é"] {
        assert!(
            matches!(EndpointName::new(bad), Err(InvalidValue::Malformed { .. })),
            "{bad}"
        );
        assert!(
            matches!(SecretLabel::new(bad), Err(InvalidValue::Malformed { .. })),
            "{bad}"
        );
    }
    let long = "a".repeat(33);
    assert_eq!(EndpointName::new(&long), Err(too_long.clone()));
    assert_eq!(SecretLabel::new(&long), Err(too_long));
}

#[test]
fn a_method_answers_the_methods_of_http_that_read_or_send() {
    let answers = EndpointMethod::ALL.map(|one| (one.to_string(), one.answers()));
    assert_eq!(
        answers,
        [
            ("GET".to_owned(), &["GET", "HEAD"][..]),
            ("POST".to_owned(), &["POST"][..])
        ]
    );
    assert_eq!(EndpointMethod::named("HEAD"), None);
}

#[test]
fn no_plugin_sees_who_a_visitor_is_or_a_proof() {
    for (given, name) in [
        ("Webhook-Id", "webhook-id"),
        ("content-type", "content-type"),
        ("webhook-timestamp", "webhook-timestamp"),
    ] {
        let header = SeenHeader::new(given).unwrap();
        assert_eq!(
            (header.as_str(), header.name().to_string()),
            (name, name.to_owned())
        );
    }
    for unseen in [
        "Authorization",
        "proxy-authorization",
        "Cookie",
        "x-api-key",
        "x-csrf-token",
        "forwarded",
        "X-Forwarded-For",
        "x-forwarded-anything",
        "x-real-ip",
        "x-client-ip",
        "x-cluster-client-ip",
        "true-client-ip",
        "cf-connecting-ip",
        "fastly-client-ip",
        "via",
        "x-hub-signature",
        "x-hub-signature-256",
        "stripe-signature",
        "x-shopify-hmac-sha256",
        "shopify-hmac-sha256",
        "x-slack-signature",
        "x-slack-request-timestamp",
        "webhook-signature",
        "x-gitlab-token",
        "",
        "a b",
        "a:b",
        "é",
    ] {
        assert!(
            matches!(SeenHeader::new(unseen), Err(InvalidValue::Malformed { .. })),
            "{unseen}"
        );
    }
    assert!(HeaderName::new(&"a".repeat(100)).is_ok());
    let too_long = InvalidValue::TooLong {
        max: 100,
        found: 101,
    };
    assert_eq!(HeaderName::new(&"a".repeat(101)), Err(too_long));
}

#[test]
fn an_endpoint_has_what_is_written_and_the_rest_as_usual() {
    let least = Endpoint::read(&POST).unwrap();
    assert_eq!(least.method(), EndpointMethod::Post);
    assert_eq!(
        least.path(),
        &EndpointPath::parse("orders/{number}/paid").unwrap()
    );
    assert_eq!(least.limit(), MessageLimit::STANDARD);
    assert_eq!(least.limit().bytes(), 65_536);
    assert!(least.description().is_none() && least.headers().is_empty() && least.proof().is_none());

    let all = WrittenEndpoint {
        description: Some("An order was paid."),
        headers: vec!["Webhook-Id", "webhook-id", "content-type"],
        largest_message: Some(1),
        proof: Some(SIGNED),
        ..POST
    };
    let all = Endpoint::read(&all).unwrap();
    assert_eq!(
        all.description().map(ShownText::as_str),
        Some("An order was paid.")
    );
    let headers: Vec<_> = all.headers().iter().map(SeenHeader::as_str).collect();
    assert_eq!(headers, ["content-type", "webhook-id"]);
    assert_eq!(all.limit().bytes(), 1);
    let need = all.proof().unwrap();
    assert_eq!(need.by, ProofKind::Signature(Form::Stripe));
    assert_eq!(
        need.to_string(),
        r#"{ signature = "stripe", secret = "signing" }"#
    );

    let read = WrittenEndpoint {
        method: Some("GET"),
        proof: Some(WrittenProof {
            token: Some("Authorization"),
            secret: Some("key"),
            ..WrittenProof::default()
        }),
        ..POST
    };
    let read = Endpoint::read(&read).unwrap();
    assert_eq!(read.limit(), MessageLimit::NONE);
    assert_eq!(
        read.proof().unwrap().to_string(),
        r#"{ token = "authorization", secret = "key" }"#
    );
}

#[test]
fn every_problem_is_at_its_field() {
    let nothing = WrittenEndpoint::default();
    assert_eq!(problems(&nothing), ["method", "path"]);
    let long = "a".repeat(501);
    let many: Vec<String> = (0..21).map(|n| format!("x-{n}")).collect();
    let wrong = WrittenEndpoint {
        method: Some("PUT"),
        path: Some("/a"),
        description: Some(&long),
        headers: many.iter().map(String::as_str).collect(),
        largest_message: Some(1_048_577),
        proof: Some(WrittenProof::default()),
    };
    assert_eq!(
        problems(&wrong),
        EndpointField::ALL.map(EndpointField::as_str)
    );
    let shown = EndpointProblem {
        at: EndpointField::Headers,
        error: InvalidValue::TooMany { max: 20 },
    };
    assert_eq!(shown.to_string(), "`headers` must have at most 20 entries");
}

#[test]
fn a_field_that_does_not_fit_the_others_is_a_problem() {
    for (field, written) in [
        (
            "headers",
            WrittenEndpoint {
                headers: vec!["cookie"],
                ..POST
            },
        ),
        (
            "largest_message",
            WrittenEndpoint {
                largest_message: Some(0),
                ..POST
            },
        ),
        (
            "largest_message",
            WrittenEndpoint {
                largest_message: Some(-1),
                ..POST
            },
        ),
        (
            "largest_message",
            WrittenEndpoint {
                method: Some("GET"),
                largest_message: Some(1),
                ..POST
            },
        ),
        (
            "proof",
            WrittenEndpoint {
                method: Some("GET"),
                proof: Some(SIGNED),
                ..POST
            },
        ),
    ] {
        assert_eq!(problems(&written), [field], "{written:?}");
    }
    for proof in [
        WrittenProof {
            secret: None,
            ..SIGNED
        },
        WrittenProof {
            secret: Some("Signing"),
            ..SIGNED
        },
        WrittenProof {
            signature: None,
            ..SIGNED
        },
        WrittenProof {
            signature: Some("md5"),
            ..SIGNED
        },
        WrittenProof {
            token: Some("x-key"),
            ..SIGNED
        },
        WrittenProof {
            signature: None,
            token: Some("x key"),
            ..SIGNED
        },
    ] {
        assert_eq!(
            problems(&WrittenEndpoint {
                proof: Some(proof),
                ..POST
            }),
            ["proof"],
            "{proof:?}"
        );
    }
    let own = WrittenEndpoint {
        headers: vec!["x-key"],
        proof: Some(WrittenProof {
            signature: None,
            token: Some("X-Key"),
            secret: Some("key"),
        }),
        ..POST
    };
    assert_eq!(problems(&own), ["headers"]);
    assert_eq!(
        MessageLimit::new(1_048_576).unwrap().bytes(),
        MessageLimit::MAX
    );
}

#[test]
fn every_form_has_its_name() {
    let names = [
        "github",
        "forgejo",
        "stripe",
        "shopify",
        "slack",
        "standard-webhooks",
    ];
    assert_eq!(Form::ALL.map(|form| form.to_string()), names);
    for name in names {
        let proof = WrittenProof {
            signature: Some(name),
            ..SIGNED
        };
        let read = Endpoint::read(&WrittenEndpoint {
            proof: Some(proof),
            ..POST
        })
        .unwrap();
        let expected = ProofKind::Signature(Form::named(name).unwrap());
        assert_eq!(read.proof().unwrap().by, expected);
    }
}

#[test]
fn no_two_endpoints_of_a_plugin_have_the_same_address_and_method() {
    let good = endpoints(&[
        ("b", "GET", "x"),
        ("a", "POST", "x"),
        ("c", "POST", "x/{y}"),
    ])
    .unwrap();
    let names: Vec<_> = good.all().keys().map(EndpointName::as_str).collect();
    assert_eq!(names, ["a", "b", "c"]);
    let conflicts = endpoints(&[
        ("a", "GET", "x/{y}"),
        ("b", "GET", "{z}/y"),
        ("c", "GET", "X/1"),
        ("d", "POST", "x/1"),
    ])
    .unwrap_err();
    let overlap = |name: &str| Conflict::Overlap {
        name: EndpointName::new(name).unwrap(),
        first: EndpointName::new("a").unwrap(),
    };
    assert_eq!(conflicts, [overlap("b"), overlap("c")]);
    assert!(
        conflicts[0]
            .to_string()
            .contains("`b` has some of the addresses of `a`")
    );

    let many = |count: usize| {
        let all: Vec<_> = (0..count)
            .map(|n| (format!("e{n}"), format!("p{n}")))
            .collect();
        let all: Vec<_> = all
            .iter()
            .map(|(name, path)| (name.as_str(), "GET", path.as_str()))
            .collect();
        endpoints(&all)
    };
    assert_eq!(many(50).unwrap().all().len(), Endpoints::MAX);
    assert_eq!(many(51), Err(vec![Conflict::TooMany]));
    assert!(Conflict::TooMany.to_string().contains("50"));
    assert!(many(0).unwrap().is_empty());
}

#[test]
fn endpoints_know_the_full_names_of_their_secrets() {
    let read = |secret| {
        let proof = Some(WrittenProof {
            secret: Some(secret),
            ..SIGNED
        });
        Endpoint::read(&WrittenEndpoint { proof, ..POST }).unwrap()
    };
    let name = |name| EndpointName::new(name).unwrap();
    let of = |path: &'static str, secret| {
        let proof = Some(WrittenProof {
            secret: Some(secret),
            ..SIGNED
        });
        Endpoint::read(&WrittenEndpoint {
            path: Some(path),
            proof,
            ..POST
        })
        .unwrap()
    };
    let open = Endpoint::read(&WrittenEndpoint {
        path: Some("open"),
        ..POST
    })
    .unwrap();
    let all = BTreeMap::from([
        (name("a"), of("a", "one")),
        (name("b"), of("b", "one")),
        (name("c"), of("c", "two")),
        (name("d"), open),
    ]);
    let endpoints = Endpoints::new(all).unwrap();
    let id = ExtensionId::parse("acme/shop").unwrap();
    let secrets = endpoints.secrets(&id).unwrap();
    let secrets: Vec<_> = secrets
        .iter()
        .map(|(label, name)| format!("{label} {name}"))
        .collect();
    assert_eq!(
        secrets,
        ["one plugin.acme.shop.one", "two plugin.acme.shop.two"]
    );

    let long = ExtensionId::parse(&format!("{0}/{0}", "a".repeat(64))).unwrap();
    let endpoints = Endpoints::new(BTreeMap::from([(name("a"), read("one"))])).unwrap();
    let (at, error) = endpoints.secrets(&long).unwrap_err();
    assert_eq!(
        (at.as_str(), error),
        (
            "a",
            InvalidValue::TooLong {
                max: 128,
                found: 140
            }
        )
    );
}

/// What an administrator is told of a new version.
#[test]
fn a_new_version_differs_by_what_is_added_changed_unproven_and_removed() {
    let read = |all: &[(&str, WrittenEndpoint<'static>)]| {
        let all = all.iter().filter_map(|(name, written)| {
            let name = EndpointName::new(name).ok()?;
            Some((name, Endpoint::read(written).ok()?))
        });
        Endpoints::new(all.collect()).unwrap_or_default()
    };
    let at = |path| WrittenEndpoint {
        path: Some(path),
        ..POST
    };
    let signed = |path| WrittenEndpoint {
        proof: Some(SIGNED),
        ..at(path)
    };
    let before = read(&[
        ("bare", signed("bare")),
        ("gone", at("gone")),
        ("moved", at("a")),
        ("same", signed("same")),
        ("stricter", at("stricter")),
        ("was", signed("orders/{number}")),
    ]);
    let now = read(&[
        ("bare", at("elsewhere")),
        ("is", at("orders/new")),
        ("moved", at("b")),
        ("other", at("other")),
        ("same", signed("same")),
        ("stricter", signed("stricter")),
    ]);
    let changes = now.changes(&before);
    let changes: Vec<_> = changes
        .iter()
        .map(|(name, change)| (name.as_str(), change.as_str()))
        .collect();
    let expected = [
        ("bare", "unproven"),
        ("gone", "removed"),
        ("is", "unproven"),
        ("moved", "changed"),
        ("other", "added"),
        ("stricter", "changed"),
        ("was", "removed"),
    ];
    assert_eq!(changes, expected);
    assert_eq!(now.changes(&now), []);
    let first = now.changes(&Endpoints::default());
    assert!(
        first
            .iter()
            .all(|(_, change)| *change == EndpointChange::Added)
    );
}
