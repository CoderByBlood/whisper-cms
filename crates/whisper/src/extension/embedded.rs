//! The default theme, whose package `whisper` holds (specs/032-default-theme research R10 to R12).

use std::path::Path;

use application::configuration::ReadError;
use application::content::{ContentEntry, EntryKind};
use application::extensions::{Entries, PackageFiles};

/// The id of the default theme.
pub const DEFAULT_THEME: &str = "whispercms/default";

/// Where [`Embedded`] has the package. No folder of a site is there, as theirs are absolute paths.
pub const PACKAGE: &str = "whisper:default-theme";

/// The public key of its publisher.
pub const PUBLISHER_KEY: &str = include_str!("../../default-theme/publisher.pub");

/// Each file with its path in the package, which `cargo xtask default-theme build` writes.
macro_rules! package {
    ($($path:literal)*) => {
        &[$((
            $path,
            include_bytes!(concat!("../../default-theme/", $path)).as_slice(),
        )),*]
    };
}

/// The files of the package. A test compares them with those of the folder.
const FILES: &[(&str, &[u8])] = package![
    "assets/mode.js"
    "assets/site.css"
    "extension.toml"
    "files.sha256"
    "files.sha256.sig"
    "module.wasm"
    "templates/404.html"
    "templates/archive.html"
    "templates/home.html"
    "templates/index.html"
    "templates/landing.html"
    "templates/layout.html"
    "templates/page.html"
    "templates/parts/above.html"
    "templates/parts/below.html"
    "templates/parts/date.html"
    "templates/parts/entry.html"
    "templates/parts/footer-menu.html"
    "templates/parts/footer.html"
    "templates/parts/item.html"
    "templates/parts/list.html"
    "templates/parts/media.html"
    "templates/parts/menu.html"
    "templates/parts/missing.html"
    "templates/parts/pages.html"
    "templates/parts/say.html"
    "templates/parts/sidebar.html"
    "templates/parts/sort.html"
    "templates/parts/widget.html"
    "templates/parts/widgets/archives.html"
    "templates/parts/widgets/categories.html"
    "templates/parts/widgets/html.html"
    "templates/parts/widgets/menu.html"
    "templates/parts/widgets/recent-posts.html"
    "templates/parts/widgets/search.html"
    "templates/parts/widgets/tag-cloud.html"
    "templates/parts/words.html"
    "templates/search.html"
    "templates/single.html"
];

/// How many folders [`FILES`] are in.
const FOLDERS: usize = 4;

/// The package of the default theme at [`PACKAGE`], whose folders can be listed too, and everywhere else what `F` has.
#[derive(Clone, Copy, Debug, Default)]
pub struct Embedded<F>(pub F);

impl<F: PackageFiles> PackageFiles for Embedded<F> {
    fn entries(&self, root: &Path, most: usize) -> Result<Entries, ReadError> {
        let Ok(folder) = root.strip_prefix(PACKAGE) else {
            return self.0.entries(root, most);
        };
        let below = FILES
            .iter()
            .filter_map(|(path, _)| Path::new(path).strip_prefix(folder).ok());
        let mut found: Vec<_> = below
            .map(|path| ContentEntry {
                path: path.to_path_buf(),
                kind: EntryKind::File,
            })
            .collect();
        let complete = most >= found.len().max(FOLDERS);
        let there = !found.is_empty();
        found.truncate(most);
        there
            .then_some(Entries { found, complete })
            .ok_or(ReadError::NotFound)
    }

    fn read(&self, path: &Path, limit: u64) -> Result<Vec<u8>, ReadError> {
        let Ok(inner) = path.strip_prefix(PACKAGE) else {
            return self.0.read(path, limit);
        };
        let file = FILES.iter().find(|(path, _)| inner == Path::new(path));
        file.ok_or(ReadError::NotFound).and_then(|(_, bytes)| {
            let fits = u64::try_from(bytes.len()).is_ok_and(|size| size <= limit);
            let bytes = fits.then(|| bytes.to_vec());
            bytes.ok_or(ReadError::TooLarge { limit })
        })
    }
}
