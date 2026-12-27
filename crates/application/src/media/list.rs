//! What `whisper library list` tells, and what `whisper validate` tells of the sources of media
//! (specs/037-media-references contracts/whisper-cli.md).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use domain::media::{Library, LibraryName, MediaReference, NotUsable};

use crate::components::first_places;
use crate::content::{CheckedContent, FromLibrary};
use crate::extensions::{InstalledExtensions, Notice, NoticeCode};

/// A source of media that a site names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedSource {
    /// Its name.
    pub name: LibraryName,
    /// The plugin that makes its addresses.
    pub plugin: String,
    /// The hosts that its media come from, or why it cannot be used.
    pub hosts: Result<BTreeSet<String>, NotUsable>,
    /// Each place in the content that uses it, as `content/posts/hello.md:14:1`, in the order of the files.
    pub places: Vec<String>,
    /// In how many files it is used.
    pub files: usize,
}

/// A source of media that visitors get nothing of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnusableSource {
    /// Its name.
    pub source: LibraryName,
    /// Why.
    pub why: NotUsable,
    /// In how many files of the content it is used.
    pub files: u64,
}

/// The sources of `library` that cannot be used, on a site of whose files so many use each as `used` says.
#[must_use]
pub fn unusable(library: &Library, used: &BTreeMap<LibraryName, u64>) -> Vec<UnusableSource> {
    let unusable = library.sources().filter_map(|(source, _, hosts)| {
        Some(UnusableSource {
            source: source.clone(),
            why: hosts.err()?.clone(),
            files: used.get(source).copied().unwrap_or(0),
        })
    });
    unusable.collect()
}

/// The files that use each source, by the `uses` of a site's content.
pub(crate) fn files_by_source(uses: &[FromLibrary]) -> BTreeMap<&LibraryName, BTreeSet<&str>> {
    let mut files: BTreeMap<&LibraryName, BTreeSet<&str>> = BTreeMap::new();
    for one in uses {
        files.entry(&one.source).or_default().insert(&one.path);
    }
    files
}

/// The sources of `library` in the order of their names, each with where `content` uses it.
#[must_use]
pub fn list(library: &Library, content: &CheckedContent) -> Vec<ListedSource> {
    let files = files_by_source(&content.from_library);
    let listed = library.sources().map(|(name, plugin, hosts)| {
        let uses = content.from_library.iter();
        let places = uses.filter(|one| one.source == *name);
        ListedSource {
            name: name.clone(),
            plugin: plugin.to_string(),
            hosts: hosts.cloned().map_err(Clone::clone),
            places: places.map(FromLibrary::place).collect(),
            files: files.get(name).map_or(0, BTreeSet::len),
        }
    });
    listed.collect()
}

/// The notices about the sources of `library`, which `file`, the site configuration, names: those that cannot be
/// used, and those that neither `content` nor a setting of `installed` uses.
#[must_use]
pub fn review_library(
    file: &Path,
    library: &Library,
    content: &CheckedContent,
    installed: &InstalledExtensions,
) -> Vec<Notice> {
    let settings = installed.settings.iter().flat_map(|one| &one.media);
    let in_settings = settings.filter_map(|one| match &one.reference {
        MediaReference::Library(source, _) => Some(source),
        _ => None,
    });
    let elsewhere: BTreeSet<_> = in_settings.chain(library.variants()).collect();
    let notice = |source: ListedSource| {
        let ListedSource {
            name,
            plugin,
            hosts,
            places,
            files,
        } = source;
        let (code, message, help) = match hosts {
            Err(why) => {
                let used = match files {
                    0 => String::new(),
                    1 => format!("; 1 file uses it: {}", first_places(&places)),
                    _ => format!("; {files} files use it: {}", first_places(&places)),
                };
                (
                    NoticeCode::LibraryNotUsable,
                    format!("the library `{name}` cannot be used, as {why}{used}"),
                    help(&why, &name, &plugin),
                )
            }
            Ok(_) if files > 0 || elsewhere.contains(&name) => return None,
            Ok(_) => (
                NoticeCode::LibraryNotUsed,
                format!("nothing uses the library `{name}`"),
                format!("reference a medium as `library:{name}/…`, or delete `[library.{name}]`"),
            ),
        };
        Some(Notice {
            code,
            file: file.to_owned(),
            message,
            help,
        })
    };
    list(library, content)
        .into_iter()
        .filter_map(notice)
        .collect()
}

/// What to do about a source `name` whose `plugin` cannot be used for the reason `why`.
fn help(why: &NotUsable, name: &LibraryName, plugin: &str) -> String {
    let what = match why {
        NotUsable::NotInstalled => format!("install `{plugin}` with `whisper extension install`"),
        NotUsable::Refused => format!("solve the problems of `{plugin}`"),
        NotUsable::NoProvider => "name a plugin that provides media".to_owned(),
        NotUsable::NotGranted => format!(
            "add `serve-media` to `capabilities` of `[grants.\"{plugin}\"]` in `policy/grants.toml`, and its hosts as \
             `media`"
        ),
        NotUsable::HostNotGranted(host) => format!(
            "add `{host}` to `media` of `[grants.\"{plugin}\"]` in `policy/grants.toml` if visitors may load from there"
        ),
        NotUsable::Lacks(value) => format!("add `{value}` to `values` of `[library.{name}]`"),
        NotUsable::Undeclared(value) => {
            format!("take `{value}` out of `values` of `[library.{name}]`")
        }
        NotUsable::NoHost(_) | NotUsable::Dots => {
            format!("correct `values` of `[library.{name}]`")
        }
    };
    format!("{what}; until then its pictures are shown as their texts")
}
