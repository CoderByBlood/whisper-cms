//! The addresses a site had in the earlier commits of its branch, and what had them
//! (specs/015-redirects research R3, R4).
//!
//! The commits of the branch's own line are gone through in order. Between two neighbours only
//! the items that may have left their address are read, as the earlier commit has them: the cost
//! follows the number of changes, not the number of commits times that of items.

mod former;
mod past;

use std::path::Path;

use domain::address::{Address, Segment};
use domain::configuration::{Fingerprint, SITE_CONFIGURATION_FILE, SiteConfiguration};
use domain::redirect::Holder;
use domain::repository::{BlobId, CommitId, FileChange, RepositoryPath};

use former::Former;
use past::Past;

use crate::configuration::{ConfigurationFiles, Value, validate_site};
use crate::content::{CONTENT_DIRECTORY, FrontMatter, split};
use crate::repository::{GitError, READ_LIMIT, SiteRepository, TreeReadError};

/// The addresses below the present base address that earlier commits had, and the words they had
/// before the number of a page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FormerAddresses {
    /// Each address visitors could have seen something at before a later commit, in the order of
    /// the addresses' keys, with everything that had it, the last to leave first. Some may still
    /// be their holder's, and a holder may be gone (research R4).
    pub addresses: Vec<(Address, Vec<Holder>)>,
    /// The page bases of earlier commits other than the present one, the last one first.
    pub page_bases: Vec<Segment>,
    /// The number of commits of the line.
    pub commits: usize,
}

/// Reads files of earlier commits.
pub(super) struct Reader<'a, R, F, M> {
    repository: &'a R,
    files: &'a F,
    front_matter: &'a M,
}

impl<R: SiteRepository, F: ConfigurationFiles, M: FrontMatter> Reader<'_, R, F, M> {
    /// The bytes of `blob`; `None` for one too large to be a site's.
    fn bytes(&self, blob: &BlobId) -> Result<Option<Vec<u8>>, GitError> {
        match self.repository.read_blob(blob, READ_LIMIT) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(TreeReadError::Git(error)) => Err(error),
            Err(_) => Ok(None),
        }
    }

    /// The site configuration that `changes` made, if they made one that can be read.
    fn settings(&self, changes: &[FileChange]) -> Result<Option<SiteConfiguration>, GitError> {
        changes
            .iter()
            .find(|change| change.path.as_str() == SITE_CONFIGURATION_FILE)
            .and_then(|change| change.is.as_ref())
            .map(|blob| self.bytes(blob))
            .transpose()
            .map(|bytes| bytes.flatten().and_then(|bytes| self.parsed(&bytes)))
    }

    /// The site configuration `bytes` hold. Its redirects are left out: they say nothing about
    /// the addresses of content, a mistake in one is no reason to pass the others over, and
    /// there may be thousands in every commit.
    fn parsed(&self, bytes: &[u8]) -> Option<SiteConfiguration> {
        let mut file = self
            .files
            .parse(Path::new(SITE_CONFIGURATION_FILE), bytes)
            .ok()?;
        if let Value::Table(settings) = &mut file.root.value {
            settings.retain(|(key, _)| key.name != "redirects");
        }
        validate_site(&file).ok()
    }

    /// The digest of the body of the content file `blob`; `None` for an empty body, which says
    /// nothing about its item, and for a file without one.
    fn body(&self, blob: &BlobId) -> Result<Option<Fingerprint>, GitError> {
        self.bytes(blob).map(|bytes| {
            bytes.and_then(|bytes| {
                split(&bytes)
                    .ok()
                    .filter(|parts| !parts.body.is_empty())
                    .map(|parts| Fingerprint::of(parts.body.as_bytes()))
            })
        })
    }
}

/// `error` of reading a whole line, with what to do about a clone without its history.
fn line_error(error: GitError) -> GitError {
    match error {
        GitError::Damaged { reason } => GitError::Damaged {
            reason: format!(
                "its history cannot be read ({reason}); redirects from changed addresses need all \
                 of it, so clone the site again with its whole history, or set \
                 `permalinks.automatic_redirects` to `false`"
            ),
        },
        other => other,
    }
}

/// The addresses that items, term archives, and listings had in the commits before `tip` on its
/// own line, each while visitors could see it there at some moment before the next commit was
/// made. An item is followed by its file, and through a rename when one commit removes a file
/// and adds another with the same body that no other file it removes or adds has.
///
/// The result depends on the repository and `tip` alone. What an earlier commit holds that
/// cannot be read is passed over: a content file in that commit, and a site configuration in
/// favour of the last one that can be read.
///
/// # Errors
///
/// [`GitError`] when the repository cannot be read, as when it does not have the whole line.
pub fn former_addresses(
    repository: &impl SiteRepository,
    files: &impl ConfigurationFiles,
    front_matter: &impl FrontMatter,
    tip: &CommitId,
) -> Result<FormerAddresses, GitError> {
    let reader = Reader {
        repository,
        files,
        front_matter,
    };
    let line = repository.line(tip).map_err(line_error)?;
    let under: Vec<RepositoryPath> = [CONTENT_DIRECTORY, SITE_CONFIGURATION_FILE]
        .into_iter()
        .filter_map(|path| RepositoryPath::new(path).ok())
        .collect();
    let mut past = Past::default();
    let mut former = Former::default();
    // A line of one commit has no earlier one.
    let commits = line.get(..).filter(|line| line.len() > 1).unwrap_or(&[]);
    let mut before = None;
    for (place, next) in commits.iter().enumerate() {
        let changes = repository.changed_files(&next.id, before, &under)?;
        let settings = reader.settings(&changes)?;
        former.pages(place, past.settings());
        for (target, address) in past.leaving(&reader, &changes, settings.as_ref(), next.time)? {
            former.left(target, address, place);
        }
        for (from, to) in past.advance(&reader, &changes, settings)? {
            former.renamed(&from, to);
        }
        before = Some(&next.id);
    }
    Ok(former.below(past.settings(), &line))
}
