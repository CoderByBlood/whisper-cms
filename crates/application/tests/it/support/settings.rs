//! A site that has settings files.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::Path;

use application::extensions::SiteSettings;
use domain::configuration::{BaseAddress, BranchName, EnvironmentName, Environments};
use testkit::fakes::FakePackageFiles;

/// The folder with the settings files.
pub const SETTINGS: &str = "/site/settings";

/// The site `https://example.org/blog/` with some environments, of which a server is for one.
pub struct Site {
    environments: Environments,
    serving: EnvironmentName,
    base: BaseAddress,
}

/// The environment `name`.
pub fn environment(name: &str) -> EnvironmentName {
    EnvironmentName::new(name).unwrap()
}

impl Site {
    /// With the environments `names`, served for the first of them.
    pub fn new(names: &[&str]) -> Self {
        let all = names.iter().map(|name| {
            let branch = BranchName::new(*name).unwrap();
            (environment(name), branch)
        });
        Self {
            environments: Environments::new(all.collect()).unwrap(),
            serving: environment(names.first().unwrap()),
            base: BaseAddress::parse("https://example.org/blog/").unwrap(),
        }
    }

    pub fn settings(&self) -> SiteSettings<'_> {
        SiteSettings {
            folder: Path::new(SETTINGS),
            environments: &self.environments,
            serving: Some(&self.serving),
            theme: None,
            base: &self.base,
            library: domain::media::Library::NONE,
        }
    }
}

/// `files` with these below [`SETTINGS`], each with its path there and its text.
pub fn with(files: FakePackageFiles, more: &[(&str, &str)]) -> FakePackageFiles {
    more.iter().fold(files, |files, (path, text)| {
        files.with_file(&Path::new(SETTINGS).join(path), *text)
    })
}
