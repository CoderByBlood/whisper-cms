//! Contract tests for versions, compatibility, and the values of a manifest
//! (specs/020-extension-packages/data-model.md), and how a manifest is written
//! (specs/024-extension-sdk/data-model.md).

use domain::configuration::InvalidValue;
use domain::content::{FieldRules, FieldType, FieldValue, Written};
use domain::endpoint::{Endpoint, EndpointName, Endpoints, WrittenEndpoint, WrittenProof};
use domain::extension::{
    Capability, EventName, ExtensionKind, ExtensionVersion, HomePage, HostInterface,
    HostRequirement, Incompatible, Manifest, Need, Parent, ShownText, VersionRange, installed_at,
};
use domain::feed::FeedPlace;
use domain::plugin_event::{
    Declaration, EventShape, LocalEventName, PluginEventName, PluginSubscription, ValueName,
    ValueUse,
};
use domain::policy::ExtensionId;
use domain::proposal::{AcceptanceRule, AcceptanceRules, Place, ScriptSources};
use domain::service::{Service, ServiceHost, Services, WrittenKey, WrittenService};
use domain::setting::{
    About, GroupField, SettingDeclaration, SettingDeclarations, SettingName, SettingType,
};
use domain::template::TemplateLanguage;
use domain::theme::{Route, Routes};

type TestResult = Result<(), InvalidValue>;

#[test]
fn versions_are_semantic_and_bounded() -> TestResult {
    let (old, new) = (
        ExtensionVersion::parse("1.9.0")?,
        ExtensionVersion::parse("1.10.0-beta.1+build")?,
    );
    assert!(old < new);
    assert_eq!(new.to_string(), "1.10.0-beta.1+build");
    for text in ["", "1", "1.2", "v1.2.3", "1.2.3 ", "01.2.3"] {
        assert!(
            matches!(
                ExtensionVersion::parse(text),
                Err(InvalidValue::Malformed { .. })
            ),
            "{text:?}"
        );
    }
    let long = format!("1.2.3-{}", "a".repeat(122));
    assert!(ExtensionVersion::parse(&long).is_ok());
    assert_eq!(
        ExtensionVersion::parse(&format!("{long}a")),
        Err(InvalidValue::TooLong {
            max: 128,
            found: 129
        })
    );
    Ok(())
}

#[test]
fn a_range_is_written_as_in_cargo() -> TestResult {
    assert_eq!(
        HostRequirement::parse(">=1.2, <1.5")?.to_string(),
        ">=1.2, <1.5"
    );
    assert_eq!(HostRequirement::parse("0.1")?.to_string(), "^0.1");
    assert!(matches!(
        HostRequirement::parse("newest"),
        Err(InvalidValue::Malformed { .. })
    ));
    assert!(matches!(
        HostRequirement::parse(&"1".repeat(129)),
        Err(InvalidValue::TooLong { .. })
    ));
    Ok(())
}

#[test]
fn a_range_that_excludes_the_host_says_who_has_to_be_updated() -> TestResult {
    let host = HostInterface::new(1, 4, 2);
    assert_eq!(host.to_string(), "1.4.2");
    for range in ["1", "^1.4", "~1.4.1", "=1.4.2", ">1.3", "<2", "*", "1.*"] {
        assert_eq!(
            HostRequirement::parse(range)?.check(&host),
            Ok(()),
            "{range}"
        );
    }
    for range in [
        "2",
        "^1.5",
        "~1.4.3",
        "=1.4.3",
        ">1.4.2",
        ">=1.5, <2",
        "2.*",
        ">1.4",
    ] {
        assert_eq!(
            HostRequirement::parse(range)?.check(&host),
            Err(Incompatible::WhisperTooOld),
            "{range}"
        );
    }
    for range in ["0.9", "~1.3", "=1.4.1", "<1.4", "<=1.4.1", ">=1.1, <1.2"] {
        assert_eq!(
            HostRequirement::parse(range)?.check(&host),
            Err(Incompatible::ExtensionTooOld),
            "{range}"
        );
    }
    Ok(())
}

#[test]
fn the_host_interface_has_a_version_of_its_own() {
    assert_eq!(HostInterface::CURRENT.to_string(), "0.3.16");
    // What was made for each version before still works.
    for range in [
        "^0.3", "^0.3.1", "^0.3.2", "^0.3.3", "^0.3.4", "^0.3.5", "^0.3.6", "^0.3.7", "^0.3.8",
        "^0.3.10", "^0.3.11", "^0.3.12", "^0.3.13", "^0.3.14", "^0.3.15", "^0.3.16",
    ] {
        let given = HostRequirement::parse(range).map(|range| range.check(&HostInterface::CURRENT));
        assert_eq!(given, Ok(Ok(())), "{range}");
    }
}

#[test]
fn texts_cannot_control_what_shows_them() -> TestResult {
    assert_eq!(
        ShownText::new("Gallery – 写真", 20)?.as_str(),
        "Gallery – 写真"
    );
    for (text, error) in [
        ("", InvalidValue::Empty),
        (" a", InvalidValue::SurroundingWhitespace),
        ("a\u{1b}[2J", InvalidValue::ControlCharacter),
        ("a\u{202e}b", InvalidValue::DirectionCharacter),
        ("a\u{2066}b", InvalidValue::DirectionCharacter),
        ("a\u{200f}b", InvalidValue::DirectionCharacter),
        ("a\u{61c}b", InvalidValue::DirectionCharacter),
        ("a\u{2028}b", InvalidValue::DirectionCharacter),
        ("abcdef", InvalidValue::TooLong { max: 5, found: 6 }),
    ] {
        assert_eq!(ShownText::new(text, 5), Err(error), "{text:?}");
    }
    Ok(())
}

#[test]
fn a_home_page_is_a_plain_web_address() -> TestResult {
    assert_eq!(
        HomePage::parse("http://Example.com/ä?b#c")?.as_str(),
        "http://example.com/%C3%A4?b#c"
    );
    for address in ["javascript:alert(1)", "file:///etc/passwd"] {
        assert!(
            matches!(HomePage::parse(address), Err(InvalidValue::Scheme { .. })),
            "{address}"
        );
    }
    for address in ["https://ana@example.com/", "https://:secret@example.com/"] {
        assert_eq!(HomePage::parse(address), Err(InvalidValue::Credentials));
    }
    assert!(matches!(
        HomePage::parse("example.com"),
        Err(InvalidValue::Malformed { .. })
    ));
    let start = "https://example.com/";
    let longest = start.to_owned() + &"a".repeat(HomePage::MAX - start.len());
    assert!(HomePage::parse(&longest).is_ok());
    let long = format!("{longest}a");
    assert!(matches!(
        HomePage::parse(&long),
        Err(InvalidValue::TooLong { max: 2_000, .. })
    ));
    Ok(())
}

#[test]
fn a_kind_has_one_name() {
    assert_eq!(ExtensionKind::named("plugin"), Some(ExtensionKind::Plugin));
    assert_eq!(ExtensionKind::named("theme"), Some(ExtensionKind::Theme));
    assert_eq!(ExtensionKind::named("Theme"), None);
    assert_eq!(ExtensionKind::Theme.to_string(), "theme");
}

#[test]
fn a_package_belongs_in_a_folder_of_its_publisher() -> TestResult {
    let id = ExtensionId::parse("acme/gallery")?;
    assert_eq!(installed_at(&id)?.as_str(), "extensions/acme/gallery");
    let manifest = Manifest::new(
        id.clone(),
        ExtensionVersion::parse("1.2.0")?,
        ExtensionKind::Plugin,
        HostRequirement::parse("^0.1")?,
    )?;
    assert_eq!(manifest.id(), &id);
    assert_eq!(manifest.place(), &installed_at(&id)?);
    assert_eq!(manifest.name, None);
    for text in ["acme./a", "acme/a.", "con/a", "acme/nul"] {
        assert!(
            matches!(
                installed_at(&ExtensionId::parse(text)?),
                Err(InvalidValue::PackagePath { .. })
            ),
            "{text}"
        );
    }
    Ok(())
}

#[test]
fn a_manifest_is_written_in_the_order_of_its_schema() -> TestResult {
    let mut plugin = Manifest::new(
        ExtensionId::parse("acme/hello")?,
        ExtensionVersion::parse("1.2.0-rc.1+build.5")?,
        ExtensionKind::Plugin,
        HostRequirement::parse(">=0.3, <0.5")?,
    )?;
    plugin.name = Some(ShownText::new("The \"Hello\" plugin", ShownText::NAME)?);
    plugin.description = Some(ShownText::new(r"Says C:\hello, in ünïcode.", 500)?);
    plugin.license = Some(ShownText::new("Apache-2.0", ShownText::LICENSE)?);
    plugin.homepage = Some(HomePage::parse("https://example.com/hello?a=\"b\"")?);
    plugin.events = [EventName::SystemStopping, EventName::RequestReceived].into();
    plugin.capabilities = [
        (Capability::ObserveRequests, Need::Optional),
        (Capability::Log, Need::Required),
    ]
    .into();
    assert_eq!(
        plugin.to_toml(),
        "schema = 1\n\
         id = \"acme/hello\"\n\
         version = \"1.2.0-rc.1+build.5\"\n\
         kind = \"plugin\"\n\
         host_interface = \">=0.3, <0.5\"\n\
         name = \"The \\\"Hello\\\" plugin\"\n\
         description = \"Says C:\\\\hello, in ünïcode.\"\n\
         license = \"Apache-2.0\"\n\
         homepage = \"https://example.com/hello?a=%22b%22\"\n\
         events = [\"request.received\", \"system.stopping\"]\n\
         \n\
         [capabilities.log]\n\
         need = \"required\"\n\
         \n\
         [capabilities.observe-requests]\n\
         need = \"optional\"\n"
    );
    let mut theme = Manifest::new(
        ExtensionId::parse("acme/look")?,
        ExtensionVersion::parse("2.0.0")?,
        ExtensionKind::Theme,
        HostRequirement::parse("^0.3")?,
    )?;
    theme.template_language = Some(TemplateLanguage::Jinja);
    let routes = ["GET post", "GET /projects/{name}/", "GET fallback"];
    let routes = routes.into_iter().filter_map(|one| Route::parse(one).ok());
    theme.routes = Routes::new(routes.collect()).ok();
    assert_eq!(
        theme.to_toml(),
        "schema = 1\nid = \"acme/look\"\nversion = \"2.0.0\"\nkind = \"theme\"\n\
         host_interface = \"^0.3\"\n\
         routes = [\"GET post\", \"GET /projects/{name}/\", \"GET fallback\"]\n\
         template_language = \"jinja\"\n"
    );
    theme.accepts = AcceptanceRules::refusing([
        AcceptanceRule::Place(Place::BodyStart),
        AcceptanceRule::ContentPolicy,
    ]);
    let end = "\"jinja\"\n\n[accepts]\ncontent_policy = false\nbody_start = false\n";
    assert!(theme.to_toml().ends_with(end), "{}", theme.to_toml());
    theme.accepts = theme.accepts.with_feeds([
        (AcceptanceRule::Status, false),
        (AcceptanceRule::Place(Place::Feed(FeedPlace::Entry)), true),
    ]);
    let end = "\n[accepts.feeds]\nstatus = false\nentry = true\n";
    assert!(theme.to_toml().ends_with(end), "{}", theme.to_toml());
    Ok(())
}

#[test]
fn a_manifest_may_say_where_scripts_should_come_from() -> TestResult {
    let mut manifest = Manifest::new(
        ExtensionId::parse("acme/stats")?,
        ExtensionVersion::parse("0.1.0")?,
        ExtensionKind::Plugin,
        HostRequirement::parse("^0.3.2")?,
    )?;
    manifest
        .capabilities
        .insert(Capability::AddScripts, Need::Optional);
    manifest
        .capabilities
        .insert(Capability::ProposeResponses, Need::Required);
    assert!(!manifest.to_toml().contains("from"));
    manifest.scripts = ScriptSources::new(&["https://b.example/js/", "https://a.example/s.js"])
        .map_err(|(_, error)| error)?;
    let expected = "[capabilities.add-scripts]\nneed = \"optional\"\n\
                    from = [\"https://a.example/s.js\", \"https://b.example/js/\"]\n\n\
                    [capabilities.propose-responses]\nneed = \"required\"\n";
    let text = manifest.to_toml();
    assert!(text.ends_with(expected), "{text}");
    Ok(())
}

/// specs/081-plugin-events contracts/configuration.md, *Manifest*.
#[test]
fn a_manifest_has_the_events_that_a_plugin_emits_and_listens_to() -> TestResult {
    let mut manifest = Manifest::new(
        ExtensionId::parse("acme/shop")?,
        ExtensionVersion::parse("0.1.0")?,
        ExtensionKind::Plugin,
        HostRequirement::parse("^0.3.3")?,
    )?;
    let shape = |values: &[(&str, &str)]| {
        let values = values
            .iter()
            .map(|(name, of)| Ok((ValueName::new(name)?, ValueUse::parse(of)?)));
        EventShape::new(values.collect::<Result<Vec<_>, InvalidValue>>()?)
    };
    let viewed = Declaration {
        shape: shape(&[("product", "text"), ("note", "text?"), ("ids", "integer[]")])?,
        description: Some(ShownText::new("Someone \"looks\".", 500)?),
    };
    let capability = (Capability::EmitEvents, Need::Required);
    manifest.capabilities = [capability].into();
    manifest.emits = [
        (LocalEventName::new("product.viewed")?, viewed),
        (LocalEventName::new("closed")?, Declaration::default()),
    ]
    .into();
    let paid = PluginSubscription {
        shape: shape(&[("total", "number")])?,
        need: Need::Optional,
    };
    manifest.listens = [
        (PluginEventName::parse("beta/pay:paid")?, paid),
        (
            PluginEventName::parse("beta/pay:failed")?,
            PluginSubscription::default(),
        ),
    ]
    .into();
    let expected = "\n[capabilities.emit-events]\nneed = \"required\"\n\n\
        [emits.\"closed\"]\n\n\
        [emits.\"product.viewed\"]\ndescription = \"Someone \\\"looks\\\".\"\n\
        values = { ids = \"integer[]\", note = \"text?\", product = \"text\" }\n\n\
        [listens.\"beta/pay:failed\"]\nneed = \"required\"\n\n\
        [listens.\"beta/pay:paid\"]\nneed = \"optional\"\nvalues = { total = \"number\" }\n";
    let text = manifest.to_toml();
    assert!(text.ends_with(expected), "{text}");
    Ok(())
}

/// specs/027-plugin-endpoints contracts/configuration.md, *Manifest*.
#[test]
fn a_manifest_has_the_endpoints_of_a_plugin() -> TestResult {
    let mut manifest = Manifest::new(
        ExtensionId::parse("acme/shop")?,
        ExtensionVersion::parse("0.1.0")?,
        ExtensionKind::Plugin,
        HostRequirement::parse("^0.3.4")?,
    )?;
    let without = manifest.to_toml();
    assert!(!without.contains("endpoints"), "{without}");
    let paid = WrittenEndpoint {
        method: Some("POST"),
        path: Some("orders/{number}/paid"),
        description: Some("An \"order\" was paid."),
        headers: vec!["webhook-id", "content-type"],
        largest_message: Some(16_384),
        proof: Some(WrittenProof {
            signature: Some("stripe"),
            secret: Some("signing"),
            token: None,
        }),
    };
    let calendar = WrittenEndpoint {
        method: Some("GET"),
        path: Some("events.ics"),
        ..WrittenEndpoint::default()
    };
    let read = |name, written| Some((EndpointName::new(name).ok()?, Endpoint::read(written).ok()?));
    let all = [read("paid", &paid), read("calendar", &calendar)];
    manifest.endpoints = Endpoints::new(all.into_iter().flatten().collect()).unwrap_or_default();
    manifest.capabilities = [(Capability::ServeEndpoints, Need::Required)].into();
    let expected = "\n[capabilities.serve-endpoints]\nneed = \"required\"\n\n\
        [endpoints.calendar]\nmethod = \"GET\"\npath = \"events.ics\"\n\n\
        [endpoints.paid]\nmethod = \"POST\"\npath = \"orders/{number}/paid\"\n\
        description = \"An \\\"order\\\" was paid.\"\n\
        headers = [\"content-type\", \"webhook-id\"]\nlargest_message = 16384\n\
        proof = { signature = \"stripe\", secret = \"signing\" }\n";
    let text = manifest.to_toml();
    assert!(text.ends_with(expected), "{text}");
    Ok(())
}

/// specs/028-outbound-network contracts/configuration.md, *Manifest*.
#[test]
fn a_manifest_has_the_services_of_a_plugin() -> TestResult {
    let mut manifest = Manifest::new(
        ExtensionId::parse("acme/shop")?,
        ExtensionVersion::parse("0.1.0")?,
        ExtensionKind::Plugin,
        HostRequirement::parse("^0.3.5")?,
    )?;
    let without = manifest.to_toml();
    assert!(!without.contains("services"), "{without}");
    let mail = WrittenService {
        description: Some("Sends a \"mail\"."),
        key: Some(WrittenKey {
            bearer: Some("mail"),
            ..WrittenKey::default()
        }),
        waits: false,
    };
    let payments = WrittenService {
        waits: true,
        ..WrittenService::default()
    };
    let read = |host, written| Some((ServiceHost::parse(host).ok()?, Service::read(written).ok()?));
    let all = [
        read("pay.example:8443", &payments),
        read("api.mail.example", &mail),
    ];
    manifest.services = Services::new(all.into_iter().flatten().collect())?;
    let expected = "host_interface = \"^0.3.5\"\n\n\
        [services.\"api.mail.example\"]\ndescription = \"Sends a \\\"mail\\\".\"\n\
        key = { bearer = \"mail\" }\n\n\
        [services.\"pay.example:8443\"]\nwait = true\n";
    let text = manifest.to_toml();
    assert!(text.ends_with(expected), "{text}");

    // Who learns of nobody can tell nothing of them.
    assert!(!manifest.tells_of_visitors());
    manifest.capabilities = [(Capability::ServeEndpoints, Need::Optional)].into();
    assert!(manifest.tells_of_visitors());
    manifest.services = Services::default();
    assert!(!manifest.tells_of_visitors());
    Ok(())
}

/// What a declaration is made of.
type Parts<'a> = (
    &'a str,
    (SettingType, bool),
    FieldRules,
    Option<Written<'a>>,
);

/// One setting of every type, with every rule.
fn singles<'a>() -> Vec<Parts<'a>> {
    let none = FieldRules::default;
    let date = |text| FieldType::Date.read(&Written::Date(text)).ok();
    let text = Written::Text;
    vec![
        (
            "currency",
            (SettingType::Choice, false),
            FieldRules {
                values: vec!["EUR".to_owned(), "a \"b\"".to_owned()],
                ..none()
            },
            Some(text("EUR")),
        ),
        (
            "factor",
            (SettingType::Decimal, false),
            FieldRules {
                min: FieldType::Decimal.read(&Written::Integer(0)).ok(),
                max: FieldType::Decimal.read(&Written::Decimal(1.5)).ok(),
                ..none()
            },
            Some(Written::Integer(1)),
        ),
        (
            "since",
            (SettingType::Date, true),
            FieldRules {
                min: date("2026-01-01T00:00:00Z"),
                max_count: Some(3),
                ..none()
            },
            Some(Written::List(vec![Written::Date("2026-12-24T08:00:00Z")])),
        ),
        (
            "note",
            (SettingType::LongText, false),
            FieldRules {
                min_length: Some(1),
                max_length: Some(20),
                ..none()
            },
            Some(text("a\n\"b\"")),
        ),
        (
            "logo",
            (SettingType::Media, false),
            none(),
            Some(text("a b.png")),
        ),
        (
            "terms",
            (SettingType::Address, false),
            none(),
            Some(text("/terms/")),
        ),
        (
            "accent",
            (SettingType::Color, false),
            none(),
            Some(text("#F0A")),
        ),
        (
            "open",
            (SettingType::Boolean, false),
            none(),
            Some(Written::Boolean(false)),
        ),
        (
            "days",
            (SettingType::Integer, true),
            FieldRules {
                min: Some(FieldValue::Integer(-1)),
                max: Some(FieldValue::Integer(90)),
                min_count: Some(2),
                ..none()
            },
            None,
        ),
    ]
}

/// What a manifest has of [`singles`].
const SINGLES: &str = r##"
[settings.currency]
type = "choice"
values = ["EUR", "a \"b\""]
default = "EUR"

[settings.factor]
type = "decimal"
min = 0.0
max = 1.5
default = 1.0

[settings.since]
type = "date"
list = true
min = 2026-01-01T00:00:00Z
max_count = 3
default = [2026-12-24T08:00:00Z]

[settings.note]
type = "long_text"
min_length = 1
max_length = 20
default = "a\u000A\"b\""

[settings.logo]
type = "media"
default = "a b.png"

[settings.terms]
type = "address"
default = "/terms/"

[settings.accent]
type = "color"
default = "#ff00aa"

[settings.open]
type = "boolean"
default = false

[settings.days]
type = "integer"
list = true
min = -1
max = 90
min_count = 2
"##;

/// A group with entries by default.
fn rates() -> Result<SettingDeclaration, InvalidValue> {
    let none = FieldRules::default;
    let text = Written::Text;
    let country = GroupField::new(
        SettingName::new("country")?,
        About {
            required: true,
            ..About::default()
        },
        (SettingType::Text, false),
        none(),
        None,
    )?;
    let since = GroupField::new(
        SettingName::new("since")?,
        About::default(),
        (SettingType::Date, false),
        none(),
        None,
    )?;
    let entry = Written::Table(vec![
        ("since", Written::Date("2026-12-24T08:00:00Z")),
        ("country", text("AT")),
    ]);
    SettingDeclaration::group(
        SettingName::new("rates")?,
        About {
            label: Some(ShownText::new("Rates", ShownText::NAME)?),
            description: Some(ShownText::new(
                "What it \"costs\".",
                ShownText::DESCRIPTION,
            )?),
            required: false,
        },
        vec![country, since],
        (Some(1), Some(50)),
        Some(&Written::List(vec![entry])),
    )
}

/// What a manifest has of [`rates`].
const RATES: &str = r#"
[settings.rates]
type = "group"
label = "Rates"
description = "What it \"costs\"."
min_count = 1
max_count = 50
default = [{ country = "AT", since = 2026-12-24T08:00:00Z }]

[settings.rates.fields.country]
type = "text"
required = true

[settings.rates.fields.since]
type = "date"
"#;

/// specs/029-extension-configuration contracts/configuration.md, *Manifest*.
#[test]
fn a_manifest_has_the_settings_of_an_extension() -> TestResult {
    let mut manifest = Manifest::new(
        ExtensionId::parse("acme/shop")?,
        ExtensionVersion::parse("0.1.0")?,
        ExtensionKind::Plugin,
        HostRequirement::parse("^0.3.6")?,
    )?;
    let without = manifest.to_toml();
    assert!(!without.contains("settings"), "{without}");
    let single = |(name, of, rules, default): Parts<'_>| {
        let name = SettingName::new(name)?;
        SettingDeclaration::single(name, About::default(), of, rules, default.as_ref())
    };
    let all = singles().into_iter().map(single).chain([rates()]);
    manifest.settings = SettingDeclarations::new(all.collect::<Result<_, _>>()?)?;
    let text = manifest.to_toml();
    assert_eq!(
        text.strip_prefix(&without),
        Some(&*format!("{SINGLES}{RATES}"))
    );
    Ok(())
}

#[test]
fn a_child_theme_names_its_parent_and_what_it_accepts() -> TestResult {
    let mut manifest = Manifest::new(
        ExtensionId::parse("acme/harbour")?,
        ExtensionVersion::parse("0.1.0")?,
        ExtensionKind::Theme,
        HostRequirement::parse("^0.3")?.with_parent(),
    )?;
    let version = ExtensionVersion::parse("0.1.0")?;
    manifest.parent = Some(Parent {
        id: ExtensionId::parse("whispercms/default")?,
        versions: VersionRange::since(&version),
    });
    manifest.accepts = AcceptanceRules::saying([
        (AcceptanceRule::Status, true),
        (AcceptanceRule::Scripts, false),
    ]);
    assert_eq!(
        manifest.to_toml(),
        "schema = 1\nid = \"acme/harbour\"\nversion = \"0.1.0\"\nkind = \"theme\"\n\
         host_interface = \"^0.3.10\"\n\n[parent]\nid = \"whispercms/default\"\n\
         version = \"^0.1.0\"\n\n[accepts]\nstatus = true\nscripts = false\n"
    );
    Ok(())
}

#[test]
fn a_range_of_versions_has_what_is_compatible() -> TestResult {
    let has = |range: &str, version: &str| -> Result<bool, InvalidValue> {
        Ok(VersionRange::parse(range)?.has(&ExtensionVersion::parse(version)?))
    };
    assert!(has("^0.1", "0.1.9")? && !has("^0.1", "0.2.0")?);
    assert!(has(">=1.2, <1.5", "1.4.9")? && !has(">=1.2, <1.5", "1.5.0")?);
    assert!(!has("^1", "1.0.0-beta.1")?);
    let early = ExtensionVersion::parse("1.0.0-beta.1+build")?;
    let since = VersionRange::since(&early);
    assert_eq!(since.to_string(), "^1.0.0-beta.1");
    assert!(since.has(&early));
    assert!(VersionRange::parse("0.1.").is_err());
    Ok(())
}
