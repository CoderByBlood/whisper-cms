//! Contract tests of keeping a certificate valid: one's own files, and one that the server obtains by
//! itself (specs/019-ingress-controller contracts/library-api.md; FR-031, FR-032, FR-035, FR-038).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::cell::Cell;
use std::path::PathBuf;
use std::sync::Arc;

use application::certificates::{
    AuthorityError, CertificateError, CertificateUse, Event, KeepAutomatic, KeepOwn, OpenError,
    Places, ProofWay, Step,
};
use application::secrets::{
    NewSecret, SecretsError, SiteEnvironments, TrustedReader, keep_certificate, read_secret,
    remove_secret, set_secret,
};
use domain::certificate::{CertificatePair, Kept, KeptError};
use domain::configuration::{BaseAddress, EnvironmentName};
use domain::secrets::{SecretName, SecretValue};
use domain::serving_way::{HostName, SiteHosts};
use jiff::{SignedDuration, Timestamp};
use testkit::fakes::{
    Asked, FakeCertificateAuthority, FakeCertificateFiles, FakeCertificateUse, FakeKeySource,
    FakeMetrics, FakeSecretsStore, fake_pair,
};

const ADDRESS: &str = "https://acme.example/dir";

/// Days after the beginning.
fn day(days: i64) -> Timestamp {
    Timestamp::from_second(days * 24 * 60 * 60).unwrap()
}

fn minutes(minutes: i64) -> SignedDuration {
    SignedDuration::from_mins(minutes)
}

fn hosts() -> SiteHosts {
    let base = BaseAddress::parse("https://a.test/").unwrap();
    SiteHosts::new(&base, vec![HostName::parse("www.a.test").unwrap()])
}

/// A certificate for the hosts from one day to another, with the key `key`.
fn lasting(from: i64, to: i64, key: &str) -> CertificatePair {
    fake_pair(&["a.test", "www.a.test"], (day(from), day(to)), "Fake", key).unwrap()
}

/// What happened in a step, each as a word.
fn words(step: &Step) -> Vec<String> {
    let word = |event: &Event| match event {
        Event::InUse(_) => "in use".to_owned(),
        Event::FilesRefused(error) => error.kind().to_owned(),
        Event::NotObtained { reason, .. } => reason.clone(),
        Event::NotStored { reason } => format!("not stored: {reason}"),
        Event::NotRenewed { last_days, .. } => format!("not renewed {last_days}"),
    };
    step.happened.iter().map(word).collect()
}

/// Files that begin with `pair`, kept in use.
struct Own {
    files: FakeCertificateFiles,
    shown: FakeCertificateUse,
    metrics: FakeMetrics,
}

impl Own {
    fn new(pair: &CertificatePair) -> Self {
        Self {
            files: FakeCertificateFiles::new(pair),
            shown: FakeCertificateUse::default(),
            metrics: FakeMetrics::default(),
        }
    }

    fn keep(&self) -> KeepOwn<&FakeCertificateFiles, &FakeCertificateUse, &FakeMetrics> {
        let paths = (PathBuf::from("chain"), PathBuf::from("key"));
        KeepOwn::new((&self.files, &self.shown, &self.metrics), paths, hosts())
    }
}

#[test]
fn ones_own_certificate_is_used_and_followed_when_its_files_change() {
    let own = Own::new(&lasting(0, 90, "one"));
    let mut keep = own.keep();
    let first = keep.step(day(1));
    assert_eq!(words(&first), ["in use"]);
    assert_eq!(first.in_use.unwrap().not_after(), day(90));
    assert_eq!(first.next, day(1) + SignedDuration::from_secs(30));
    assert_eq!(words(&keep.step(day(2))), [""; 0]);
    own.files.replace(&lasting(2, 92, "two"));
    let second = keep.step(day(3));
    assert_eq!(words(&second), ["in use"]);
    assert_eq!(second.in_use.unwrap().not_after(), day(92));
    assert_eq!(own.shown.in_use().len(), 2);
}

#[test]
fn ones_own_certificate_is_followed_for_the_hosts_that_the_site_has_now() {
    let own = Own::new(&lasting(0, 90, "one"));
    let mut keep = own.keep();
    keep.step(day(1));
    let base = BaseAddress::parse("https://b.test/").unwrap();
    keep.serve(SiteHosts::new(&base, Vec::new()));
    // The one in use stays, whatever it is for.
    assert_eq!(words(&keep.step(day(2))), [""; 0]);
    // The next must be for the new host, and need not be for the former ones.
    own.files.replace(&lasting(2, 92, "two"));
    keep.step(day(3));
    assert_eq!(words(&keep.step(day(3))), ["not_covered"]);
    let next = fake_pair(&["b.test"], (day(2), day(92)), "Fake", "three");
    own.files.replace(&next.unwrap());
    assert_eq!(words(&keep.step(day(4))), ["in use"]);
}

#[test]
fn nothing_is_in_use_while_ones_own_certificate_cannot_be_used() {
    let wrong_key = CertificatePair::new(
        lasting(0, 90, "one").chain().to_owned(),
        SecretValue::new(b"two".to_vec()).unwrap(),
    );
    let one_host = fake_pair(&["a.test"], (day(0), day(90)), "Fake", "key");
    for (pair, kind) in [
        (wrong_key.unwrap(), "key_does_not_fit"),
        (one_host.unwrap(), "not_covered"),
        (lasting(2, 90, "key"), "not_yet_valid"),
        (lasting(0, 1, "key"), "ended"),
    ] {
        let own = Own::new(&pair);
        let mut keep = own.keep();
        let step = keep.step(day(1));
        assert_eq!(words(&step), [kind]);
        assert_eq!(step.in_use, None);
        assert_eq!(own.shown.in_use(), []);
    }
}

#[test]
fn files_that_cannot_be_used_leave_the_old_certificate_and_are_told_once() {
    let own = Own::new(&lasting(0, 90, "one"));
    let mut keep = own.keep();
    keep.step(day(1));
    // Half-replaced at one look, and whole at the next: nothing is told.
    let next = lasting(1, 91, "two");
    own.files.replace_texts(next.chain(), "one");
    let half = keep.step(day(2));
    assert_eq!(words(&half), [""; 0]);
    assert_eq!(half.in_use.unwrap().not_after(), day(90));
    own.files.replace(&next);
    assert_eq!(words(&keep.step(day(2))), ["in use"]);
    // Wrong for longer: told at the second look, and not again.
    own.files.replace_texts("nonsense", "two");
    let told: Vec<_> = (0..4).map(|_| words(&keep.step(day(3)))).collect();
    assert_eq!(
        told,
        [vec![], vec!["unreadable".to_owned()], vec![], vec![]]
    );
    // Another reason is another matter.
    own.files.fail(CertificateError::KeyDoesNotFit);
    let told: Vec<_> = (0..3).map(|_| words(&keep.step(day(3)))).collect();
    assert_eq!(told, [vec![], vec!["key_does_not_fit".to_owned()], vec![]]);
}

#[test]
fn a_certificate_that_was_not_renewed_is_told_of_every_day() {
    let own = Own::new(&lasting(0, 90, "one"));
    let mut keep = own.keep();
    let mut at = |hours: i64| {
        let now = day(0) + SignedDuration::from_hours(hours);
        words(&keep.step(now))
    };
    let nothing: [&str; 0] = [];
    assert_eq!(at(60 * 24 - 1), ["in use"]);
    assert_eq!(at(60 * 24), ["not renewed false"]);
    assert_eq!(at(60 * 24 + 23), nothing);
    assert_eq!(at(61 * 24), ["not renewed false"]);
    assert_eq!(at(82 * 24 + 23), ["not renewed false"]);
    // The last seven days are another matter, told at once.
    assert_eq!(at(83 * 24), ["not renewed true"]);
    assert_eq!(at(83 * 24 + 23), nothing);
    assert_eq!(at(91 * 24), ["not renewed true"]);
}

/// A server that keeps a certificate by itself, over any number of starts.
struct Automatic {
    authority: FakeCertificateAuthority,
    store: Arc<FakeSecretsStore>,
    keys: Arc<FakeKeySource>,
    metrics: FakeMetrics,
    now: Cell<Timestamp>,
}

type Keeping<'a> = KeepAutomatic<
    &'a FakeCertificateAuthority,
    FakeSecretsStore,
    FakeKeySource,
    &'a FakeCertificateUse,
    &'a FakeMetrics,
>;

impl Automatic {
    fn new() -> Self {
        Self {
            authority: FakeCertificateAuthority::default(),
            store: Arc::default(),
            keys: Arc::new(FakeKeySource::platform()),
            metrics: FakeMetrics::default(),
            now: Cell::new(day(0)),
        }
    }

    fn open_with<'a>(
        &'a self,
        shown: &'a FakeCertificateUse,
        address: &str,
        hosts: SiteHosts,
    ) -> Result<Keeping<'a>, OpenError> {
        let places = Places {
            store: Arc::clone(&self.store),
            keys: Arc::clone(&self.keys),
            environment: production(),
            shown,
        };
        KeepAutomatic::open(
            (&self.authority, address),
            places,
            &self.metrics,
            hosts,
            true,
        )
    }

    /// Starts a server that shows its certificates with `shown`.
    fn open<'a>(&'a self, shown: &'a FakeCertificateUse) -> Keeping<'a> {
        self.open_with(shown, ADDRESS, hosts()).unwrap()
    }

    /// One step at `now`.
    fn step(&self, keep: &mut Keeping<'_>, now: Timestamp) -> Step {
        self.now.set(now);
        self.authority.at(now);
        keep.step(&|| self.now.get())
    }

    /// The orders so far: the way, and whether each replaces another certificate.
    fn orders(&self) -> Vec<(ProofWay, bool)> {
        let order = |asked: Asked| match asked {
            Asked::Obtain { way, replaces, .. } => Some((way, replaces)),
            _ => None,
        };
        self.authority
            .asked()
            .into_iter()
            .filter_map(order)
            .collect()
    }

    /// What is stored.
    fn kept(&self) -> Kept {
        let name = SecretName::automatic_certificate();
        let reader = TrustedReader::CertificateKeeper;
        let value = read_secret(
            &*self.store,
            &*self.keys,
            &self.metrics,
            reader,
            &production(),
            &name,
        );
        Kept::parse(&value.unwrap()).unwrap()
    }
}

fn production() -> EnvironmentName {
    EnvironmentName::new("production").unwrap()
}

#[test]
fn the_first_certificate_is_obtained_and_kept() {
    let server = Automatic::new();
    let shown = FakeCertificateUse::default();
    let mut keep = server.open(&shown);
    let first = server.step(&mut keep, day(0));
    assert_eq!((words(&first), first.next), (vec![], day(0)));
    assert_eq!(server.authority.asked(), []);
    let second = server.step(&mut keep, day(0));
    assert_eq!(words(&second), ["in use"]);
    assert_eq!(second.next, day(0) + SignedDuration::from_secs(30));
    let names = vec!["a.test".to_owned(), "www.a.test".to_owned()];
    assert_eq!(
        server.authority.asked(),
        [
            Asked::Register,
            Asked::Obtain {
                account: "account 1".to_owned(),
                names: names.clone(),
                way: ProofWay::Tls,
                replaces: false,
            },
        ]
    );
    let kept = server.kept();
    assert_eq!((kept.names, kept.attempts.failures()), (names, 0));
    assert!(kept.pair.is_some() && kept.account.is_some());

    // Another start uses it, without asking.
    let shown = FakeCertificateUse::default();
    let mut keep = server.open(&shown);
    let again = server.step(&mut keep, day(1));
    assert_eq!(words(&again), ["in use"]);
    assert_eq!(shown.in_use().len(), 1);
    assert_eq!(server.authority.asked().len(), 2);
}

#[test]
fn a_certificate_is_renewed_with_a_third_of_its_time_left_or_when_advised() {
    let server = Automatic::new();
    let shown = FakeCertificateUse::default();
    let mut keep = server.open(&shown);
    server.step(&mut keep, day(0));
    server.step(&mut keep, day(0));
    let early = day(60) - SignedDuration::from_secs(10);
    let waiting = server.step(&mut keep, early);
    assert_eq!((words(&waiting), waiting.next), (vec![], day(60)));
    let renewed = server.step(&mut keep, day(60));
    assert_eq!(words(&renewed), ["in use"]);
    assert_eq!(renewed.in_use.unwrap().not_after(), day(150));
    assert_eq!(
        server.orders(),
        [(ProofWay::Tls, false), (ProofWay::Tls, true)]
    );

    server.authority.advise(Some(day(70)));
    let asked = server.authority.asked().len();
    assert_eq!(words(&server.step(&mut keep, day(61))), [""; 0]);
    assert_eq!(
        words(&server.step(&mut keep, day(61) + minutes(719))),
        [""; 0]
    );
    assert_eq!(
        server.authority.asked().len(),
        asked + 1,
        "asked twice a day"
    );
    // No answer leaves the last advice.
    server.authority.fail(AuthorityError::TimedOut);
    assert_eq!(words(&server.step(&mut keep, day(62))), [""; 0]);
    server.authority.fail(AuthorityError::TimedOut);
    server.authority.fail(AuthorityError::TimedOut);
    let refused = server.step(&mut keep, day(70));
    assert_eq!(words(&refused).len(), 1, "{refused:?}");
    server.authority.advise(None);
    let renewed = server.step(&mut keep, day(70) + minutes(1));
    assert_eq!(renewed.in_use.unwrap().not_after(), day(160) + minutes(1));
}

#[test]
fn failures_wait_longer_take_the_ways_by_turns_and_survive_a_new_start() {
    let server = Automatic::new();
    let refused = |not_before| AuthorityError::Refused {
        reason: "too many".to_owned(),
        not_before,
    };
    server.authority.fail(AuthorityError::Unreachable {
        reason: "no network".to_owned(),
    });
    let shown = FakeCertificateUse::default();
    let mut keep = server.open(&shown);
    server.step(&mut keep, day(0));
    let first = server.step(&mut keep, day(0));
    assert_eq!(
        words(&first),
        ["the certificate authority cannot be reached: no network"]
    );
    assert_eq!(first.in_use, None);
    assert_eq!(server.orders(), []);
    // A new start before the time does not ask.
    let asked = server.authority.asked().len();
    let mut keep = server.open(&shown);
    server.step(&mut keep, day(0) + SignedDuration::from_secs(40));
    let early = server.step(&mut keep, day(0) + SignedDuration::from_secs(50));
    assert_eq!(early.next, day(0) + minutes(1));
    assert_eq!(server.authority.asked().len(), asked);
    // The second failure waits longer.
    server.authority.fail(AuthorityError::NoWay {
        host: "a.test".to_owned(),
    });
    let second = server.step(&mut keep, day(0) + minutes(1));
    let Some(Event::NotObtained { next, .. }) = second.happened.first() else {
        panic!("{second:?}")
    };
    assert_eq!(*next, day(0) + minutes(11));
    server.step(&mut keep, day(0) + minutes(11));
    let ways: Vec<ProofWay> = server.orders().into_iter().map(|(way, _)| way).collect();
    assert_eq!(ways, [ProofWay::Tls]);
    // A proxy that does not lead to the authority is tried again just as soon (specs/028 FR-035).
    let server = Automatic::new();
    server.authority.fail(AuthorityError::Proxy {
        reason: "403".to_owned(),
    });
    let mut keep = server.open(&shown);
    server.step(&mut keep, day(0));
    let failed = server.step(&mut keep, day(0));
    let Some(Event::NotObtained { next, .. }) = failed.happened.first() else {
        panic!("{failed:?}")
    };
    assert_eq!(*next, day(0) + minutes(1));
    server.step(&mut keep, day(0) + minutes(1));
    assert_eq!(server.orders(), [(ProofWay::Http, false)]);
    // A moment that the authority tells is kept to.
    let server = Automatic::new();
    let mut keep = server.open(&shown);
    server.step(&mut keep, day(0));
    server.step(&mut keep, day(0));
    server.authority.fail(AuthorityError::TimedOut);
    server.authority.fail(refused(Some(day(60) + minutes(500))));
    let failed = server.step(&mut keep, day(60));
    let Some(Event::NotObtained { next, .. }) = failed.happened.first() else {
        panic!("{failed:?}")
    };
    assert_eq!(*next, day(60) + minutes(500));
    assert!(failed.in_use.is_some(), "the old one stays");
    server.step(&mut keep, day(60) + minutes(500));
    let ways: Vec<ProofWay> = server.orders().into_iter().map(|(way, _)| way).collect();
    assert_eq!(ways, [ProofWay::Tls, ProofWay::Tls, ProofWay::Http]);
}

#[test]
fn an_attempt_is_stored_before_it_is_made() {
    let server = Automatic::new();
    let shown = FakeCertificateUse::default();
    let mut keep = server.open(&shown);
    server.step(&mut keep, day(0));
    server.store.set_fail_writes(true);
    let step = server.step(&mut keep, day(0));
    assert!(
        words(&step)[0].contains("cannot be read or written"),
        "{step:?}"
    );
    assert_eq!(server.authority.asked(), [], "nobody is asked");

    // One that is cut off counts as a failure.
    server.store.set_fail_writes(false);
    let before = server.authority.asked().len();
    let mut keep = server.open(&shown);
    server.step(&mut keep, day(1));
    server.authority.fail(AuthorityError::TimedOut);
    server.step(&mut keep, day(1));
    assert_eq!(server.kept().attempts.not_before(), day(1) + minutes(1));
    assert_eq!(server.authority.asked().len(), before + 1);
}

#[test]
fn a_certificate_that_cannot_be_stored_is_used_all_the_same() {
    let server = Automatic::new();
    let shown = FakeCertificateUse::default();
    let mut keep = server.open(&shown);
    server.step(&mut keep, day(0));
    // The attempt and the account are stored before.
    server.store.fail_writes_after(2);
    let step = server.step(&mut keep, day(0));
    assert!(step.in_use.is_some());
    let words = words(&step);
    assert_eq!(words[0], "in use");
    assert!(words[1].starts_with("not stored: "), "{words:?}");
}

#[test]
fn what_an_authority_gives_is_checked_before_it_is_used() {
    let server = Automatic::new();
    let shown = FakeCertificateUse::default();
    server.authority.give_names(&["b.test"]);
    let mut keep = server.open(&shown);
    server.step(&mut keep, day(0));
    let step = server.step(&mut keep, day(0));
    assert!(words(&step)[0].contains("is not for `a.test`"), "{step:?}");
    assert_eq!((step.in_use, shown.in_use()), (None, vec![]));
}

#[test]
fn an_account_that_the_authority_forgot_is_made_again() {
    let server = Automatic::new();
    let shown = FakeCertificateUse::default();
    let mut keep = server.open(&shown);
    server.step(&mut keep, day(0));
    server.step(&mut keep, day(0));
    // The advice is asked for first.
    server.authority.fail(AuthorityError::UnknownAccount);
    server.authority.fail(AuthorityError::UnknownAccount);
    server.step(&mut keep, day(60));
    assert!(server.kept().account.is_none());
    server.step(&mut keep, day(60) + minutes(1));
    let account = server.kept().account.unwrap();
    assert_eq!(account.expose(), b"account 2");
}

#[test]
fn other_names_or_another_authority_begin_anew() {
    let server = Automatic::new();
    let shown = FakeCertificateUse::default();
    let mut keep = server.open(&shown);
    server.step(&mut keep, day(0));
    server.step(&mut keep, day(0));
    let one = || SiteHosts::new(&BaseAddress::parse("https://a.test/").unwrap(), vec![]);
    let mut keep = server.open_with(&shown, ADDRESS, one()).unwrap();
    assert_eq!(words(&server.step(&mut keep, day(1))), [""; 0]);
    assert_eq!(words(&server.step(&mut keep, day(1))), ["in use"]);
    assert_eq!(server.kept().account.unwrap().expose(), b"account 1");
    let elsewhere = "https://other.example/";
    let mut keep = server.open_with(&shown, elsewhere, one()).unwrap();
    server.step(&mut keep, day(2));
    server.step(&mut keep, day(2));
    assert_eq!(server.kept().account.unwrap().expose(), b"account 2");
}

#[test]
fn a_server_that_cannot_keep_certificates_does_not_begin() {
    let server = Automatic::new();
    let shown = FakeCertificateUse::default();
    let open = || server.open_with(&shown, ADDRESS, hosts()).err();
    let put = |text: &str| {
        let value = SecretValue::new(text.as_bytes().to_vec()).unwrap();
        let (store, keys) = (&*server.store, &*server.keys);
        keep_certificate(store, keys, &server.metrics, &production(), value, day(0)).unwrap();
    };
    // Without a key, nothing could be kept, also before there is anything.
    server.keys.set_unavailable(true);
    assert!(matches!(open(), Some(OpenError::Secrets(_))));
    server.keys.set_unavailable(false);
    put("format 2\n");
    assert_eq!(open(), Some(OpenError::Kept(KeptError::Newer)));
    put("what?");
    assert_eq!(open(), Some(OpenError::Kept(KeptError::Damaged)));
    server.keys.set_unavailable(true);
    let error = open().unwrap();
    assert!(matches!(
        error,
        OpenError::Secrets(SecretsError::KeyUnavailable { .. })
    ));
    assert!(error.to_string().contains("secrets store"), "{error}");
}

#[test]
fn only_the_server_writes_its_certificate_and_anyone_may_remove_it() {
    let server = Automatic::new();
    let environments = [production()];
    let new = NewSecret {
        environment: "production",
        name: SecretName::automatic_certificate(),
        value: SecretValue::new(vec![1]).unwrap(),
        now: day(0),
    };
    let environments = SiteEnvironments::Defined(&environments);
    let (store, keys) = (&*server.store, &*server.keys);
    let refused = set_secret(store, keys, &server.metrics, environments, new).unwrap_err();
    assert_eq!(refused.kind(), "reserved");
    assert!(refused.to_string().contains("tls.automatic"), "{refused}");
    let shown = FakeCertificateUse::default();
    let mut keep = server.open(&shown);
    server.step(&mut keep, day(0));
    server.step(&mut keep, day(0));
    let name = SecretName::automatic_certificate();
    assert_eq!(
        remove_secret(store, keys, &server.metrics, &production(), &name),
        Ok(())
    );
}

#[test]
fn every_reason_has_its_own_name_and_says_what_is_wrong() {
    let path = || PathBuf::from("file.pem");
    let text = || "why".to_owned();
    let certificate = [
        CertificateError::Unreadable { reason: text() },
        CertificateError::KeyDoesNotFit,
        CertificateError::NotCovered { host: text() },
        CertificateError::NotYetValid {
            from: day(2),
            now: day(1),
        },
        CertificateError::Ended {
            at: day(1),
            now: day(2),
        },
        CertificateError::Io {
            path: path(),
            reason: text(),
        },
        CertificateError::KeyFileExposed { path: path() },
        CertificateError::TooLarge { path: path() },
    ];
    let authority = [
        AuthorityError::Unreachable { reason: text() },
        AuthorityError::Proxy { reason: text() },
        AuthorityError::TimedOut,
        AuthorityError::Refused {
            reason: text(),
            not_before: None,
        },
        AuthorityError::UnknownAccount,
        AuthorityError::Unproved {
            host: text(),
            reason: text(),
        },
        AuthorityError::NoWay { host: text() },
        AuthorityError::Invalid { reason: text() },
    ];
    let refusals: Vec<&str> = certificate.iter().map(CertificateError::refusal).collect();
    assert_eq!(
        refusals,
        [
            "certificate_unreadable",
            "certificate_key",
            "certificate_names",
            "certificate_time",
            "certificate_time",
            "certificate_unreadable",
            "key_file_exposed",
            "certificate_unreadable",
        ]
    );
    let mut kinds: Vec<&str> = certificate.iter().map(CertificateError::kind).collect();
    kinds.extend(authority.iter().map(AuthorityError::kind));
    let messages = certificate.iter().map(ToString::to_string);
    let messages: Vec<String> = messages
        .chain(authority.iter().map(ToString::to_string))
        .collect();
    assert!(
        messages.iter().all(|message| message.len() > 20),
        "{messages:?}"
    );
    let count = kinds.len();
    kinds.sort_unstable();
    kinds.dedup();
    assert_eq!(kinds.len(), count);
}

/// Whoever has a reference to what shows certificates learns the same from it.
#[test]
fn a_reference_knows_what_a_certificate_lacks() {
    fn lacking(shown: impl CertificateUse) -> Option<String> {
        shown.lacks(&hosts())
    }
    let shown = FakeCertificateUse::default();
    assert_eq!(lacking(&shown).as_deref(), Some("a.test"));
}
