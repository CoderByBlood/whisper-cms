//! Contract tests of the rendered starter files: each parses and validates back to the same
//! values and explains every setting.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use adapter_config::{parse, render_settings, render_site_configuration};
use application::configuration::{
    Overrides, Position, SETTINGS_SCHEMA, SITE_SCHEMA, SourceFile, validate_settings, validate_site,
};
use domain::configuration::{
    BaseAddress, BranchName, EnvironmentName, Environments, InstanceSettings, InvalidValue,
    KeySourceSettings, RepositorySource, SiteConfiguration, SiteDescription, SiteDirectory,
    SiteTitle, TimeZoneName,
};
use domain::repository::CommitId;

fn site(description: Option<&str>) -> Result<SiteConfiguration, InvalidValue> {
    Ok(SiteConfiguration::new(
        SiteTitle::new("Ann's \"notes\" \\ ☕")?,
        description.map(SiteDescription::new).transpose()?,
        BaseAddress::parse("http://localhost:8080/")?,
        TimeZoneName::parse("America/New_York")?,
        Environments::new(BTreeMap::from([
            (
                EnvironmentName::new("production")?,
                BranchName::new("main")?,
            ),
            (
                EnvironmentName::new("preview")?,
                BranchName::new("preview/next")?,
            ),
        ]))?,
    ))
}

fn file(path: &str, text: &str) -> Result<SourceFile, Vec<(Position, String)>> {
    parse(text).map(|root| SourceFile {
        path: PathBuf::from(path),
        root,
    })
}

#[test]
fn the_starter_site_configuration_validates_back_to_the_same_values() {
    for description in [None, Some("Line one\nline \"two\"")] {
        let site = site(description).unwrap();
        let text = render_site_configuration(&site);
        let read = validate_site(&file("/s/site.toml", &text).unwrap()).unwrap();
        assert_eq!(read, site, "{text}");
        assert_eq!(read.fingerprint(), site.fingerprint());
    }
}

#[test]
fn the_starter_site_configuration_explains_every_setting_and_shows_examples() {
    let text = render_site_configuration(&site(None).unwrap());
    for field in SITE_SCHEMA {
        assert!(
            text.contains(&format!("# {}\n", field.summary)),
            "{}",
            field.name
        );
    }
    assert!(text.contains("# description = "));
    assert!(text.contains("# staging = \"staging\""));
    assert!(text.contains("# default_category = "));
    assert!(text.contains("# [taxonomies.series]"));
    assert!(text.contains("docs/configuration.md"));
}

#[test]
fn a_site_s_own_taxonomies_and_default_category_read_back_equal() {
    use domain::content::{ContentKind, Taxonomies, Taxonomy, TaxonomySlug, TermName, TermPath};
    use std::collections::BTreeSet;
    let declared = |slug: &str, name: &str, hierarchical: bool, kinds: &[ContentKind]| {
        Taxonomy::new(
            TaxonomySlug::new(slug).unwrap(),
            TermName::new(name).unwrap(),
            hierarchical,
            kinds.iter().copied().collect::<BTreeSet<_>>(),
        )
        .unwrap()
    };
    let taxonomies = Taxonomies::new(
        vec![
            declared("series", "Series \"one\"", true, &[ContentKind::Post]),
            declared(
                "audience",
                "Audience",
                false,
                &[ContentKind::Post, ContentKind::Page],
            ),
        ],
        Some(TermPath::new("news/general").unwrap()),
    )
    .unwrap();
    let site = site(None).unwrap().with_taxonomies(taxonomies);
    let text = render_site_configuration(&site);
    let read = validate_site(&file("/s/site.toml", &text).unwrap()).unwrap();
    assert_eq!(read, site, "{text}");
    assert_eq!(read.fingerprint(), site.fingerprint());
    assert!(!text.contains("# [taxonomies.series]"), "{text}");
    assert!(!text.contains("# default_category"), "{text}");
}

#[test]
fn the_settings_file_validates_back_to_the_same_values() {
    let directory = SiteDirectory::new(std::env::temp_dir().join("site \"q\"")).unwrap();
    let sources = [
        None,
        Some(RepositorySource::parse("git@example.com:me/site.git", Path::new("/")).unwrap()),
        Some(RepositorySource::Local(std::env::temp_dir().join("repo"))),
    ];
    let key_file = std::env::temp_dir().join("whisper \"key\"");
    let keys = [
        KeySourceSettings::Platform,
        KeySourceSettings::file(key_file, &directory).unwrap(),
        KeySourceSettings::Environment,
    ];
    let certificates = [
        None,
        Some(std::env::temp_dir().join("git \"authority\".pem")),
        None,
    ];
    let commit = CommitId::from_bytes([0xab; 20]);
    let commits = [None, Some(commit), None];
    let others = certificates.into_iter().zip(commits);
    for ((repository, secrets), (certificate, commit)) in sources.into_iter().zip(keys).zip(others)
    {
        let settings = InstanceSettings::new(directory.clone(), repository)
            .with_repository_certificate(certificate)
            .with_trusted_commit(commit)
            .with_secrets(secrets);
        let text = render_settings(&settings);
        let path = std::env::temp_dir().join("instance.toml");
        let read = validate_settings(
            Some(&file(&path.to_string_lossy(), &text).unwrap()),
            &Overrides::default(),
        )
        .unwrap();
        assert_eq!(read, settings, "{text}");
        for field in SETTINGS_SCHEMA {
            assert!(
                text.contains(&format!("# {}\n", field.summary)),
                "{}",
                field.name
            );
        }
    }
}

#[test]
fn the_signers_file_says_who_may_change_what() {
    let text = adapter_config::render_signers(&application::policy::default_signers());
    assert!(
        text.ends_with("[[rules]]\npaths = [\"*\"]\nroles = [\"administrator\"]\nadmins = []\n"),
        "{text}"
    );
    assert!(text.contains("kind = \"signers\""), "{text}");
    assert!(text.contains("Reference: docs/policy.md"), "{text}");
}

/// A policy set of `roles` with the starter identities of `admin:<admin>`, an extension of its
/// own, and a second, disabled admin.
fn policy_set(
    roles: Vec<domain::policy::Role>,
    admin: &str,
) -> Result<(domain::policy::PolicySet, application::policy::Identities), String> {
    use domain::policy::{
        AdminIdentity, DisplayName, ExtensionId, ExtensionSelector, IdentityName, PolicySet,
        RoleName,
    };
    let text = |e: InvalidValue| e.to_string();
    let mut identities = application::policy::Identities::starter(
        IdentityName::new(admin).map_err(text)?,
        DisplayName::new("Ana \"the admin\" Lima ☕").map_err(text)?,
        vec![
            testkit::git::Signer::new(1)?.key().clone(),
            testkit::git::Signer::new(2)?.key().clone(),
        ],
    );
    identities.admins.push(AdminIdentity::new(
        IdentityName::new("old").map_err(text)?,
        DisplayName::new("Old").map_err(text)?,
        [RoleName::new("author").map_err(text)?].into(),
        true,
    ));
    identities.extensions.insert(
        ExtensionSelector::One(ExtensionId::parse("acme/seo.tools").map_err(text)?),
        [RoleName::new("extension").map_err(text)?].into(),
    );
    let set = PolicySet::new(
        roles,
        identities.admins.clone(),
        identities.systems.clone(),
        identities.extensions.clone(),
        application::policy::default_signers(),
    )
    .map_err(|e| format!("{e:?}"))?;
    Ok((set, identities))
}

#[test]
fn the_starter_policy_validates_back_to_the_same_values() {
    use adapter_config::{render_identities, render_roles, render_signers};
    use application::policy::{default_roles, default_signers, validate_policy_files};
    for admin in ["ana", "ana.lima", "0-admin_x"] {
        let (set, identities) = policy_set(default_roles(), admin).unwrap();
        let roles = render_roles(&default_roles());
        let people = render_identities(&identities);
        let signers = render_signers(&default_signers());
        let files = [
            file("/s/policy/roles.toml", &roles).unwrap(),
            file("/s/policy/identities.toml", &people).unwrap(),
            file("/s/policy/signers.toml", &signers).unwrap(),
        ];
        let read = validate_policy_files(Path::new("/s/policy"), &files).unwrap();
        assert_eq!(read, set, "{roles}\n{people}");
        assert_eq!(render_roles(&default_roles()), roles, "rendering is stable");
    }
}

#[test]
fn the_starter_policy_explains_each_role_and_section() {
    use adapter_config::{render_identities, render_roles};
    use application::policy::default_roles;
    let roles = render_roles(&default_roles());
    for role in default_roles() {
        let description = role.description().unwrap().as_str();
        assert!(
            roles.contains(&format!("# {description}\n[roles.{}]", role.name())),
            "{}",
            role.name()
        );
    }
    assert!(roles.contains("Reference: docs/policy.md"));
    let (_, identities) = policy_set(default_roles(), "ana").unwrap();
    let people = render_identities(&identities);
    for section in [
        "# Admins:",
        "# System identities:",
        "# Extensions, by `publisher/name`",
    ] {
        assert!(people.contains(section), "{section}\n{people}");
    }
    assert!(
        people.contains("[extensions.\"acme/seo.tools\"]"),
        "{people}"
    );
    assert!(
        people.contains("[admins.old]\nname = \"Old\"\nroles = [\"author\"]\ndisabled = true"),
        "{people}"
    );
}

#[test]
fn roles_without_descriptions_render_and_validate_back() {
    use adapter_config::{render_identities, render_roles, render_signers};
    use application::policy::{default_roles, default_signers, validate_policy_files};
    use domain::policy::{DisplayName, Role};
    let roles: Vec<Role> = default_roles()
        .into_iter()
        .enumerate()
        .map(|(n, role)| {
            let description = match n {
                0 => None,
                1 => Some(DisplayName::new("Says \"hi\" ☕").unwrap()),
                _ => role.description().cloned(),
            };
            Role::new(
                role.name().clone(),
                description,
                role.includes().clone(),
                role.grants().cloned().collect::<Vec<_>>(),
            )
        })
        .collect();
    let (set, identities) = policy_set(roles.clone(), "ana").unwrap();
    let text = render_roles(&roles);
    assert!(!text.contains("# \n"), "{text}");
    assert!(text.contains("\n\n[roles.contributor]\nincludes"), "{text}");
    assert!(text.contains("# Says \"hi\" ☕\n[roles.author]"), "{text}");
    let files = [
        file("/s/policy/roles.toml", &text).unwrap(),
        file("/s/policy/identities.toml", &render_identities(&identities)).unwrap(),
        file(
            "/s/policy/signers.toml",
            &render_signers(&default_signers()),
        )
        .unwrap(),
    ];
    assert_eq!(
        validate_policy_files(Path::new("/s/policy"), &files).unwrap(),
        set
    );
}
