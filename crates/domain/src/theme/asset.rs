//! The assets of a theme: which files they are, where they are served, and as what (research R12).

use std::collections::BTreeMap;
use std::sync::Arc;

use super::inheritance::{Merged, Origin, merge};
use crate::address::{Address, RequestPath};
use crate::extension::{Digest, FileList, FileRole, PackagePath};
use crate::media::MediaType;

/// The folder of assets, at the top of a package and of the site's addresses.
const FOLDER: &str = "assets";

/// How many hexadecimal digits of an asset's SHA-256 its address has.
const VERSION: usize = 16;

/// The path of an asset in a package, such as `assets/css/site.css`, with a name whose ending says its
/// type.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AssetPath(PackagePath);

impl AssetPath {
    /// `path`, if it is that of an asset with a type that a theme's files may have.
    ///
    /// ```
    /// use domain::extension::PackagePath;
    /// use domain::theme::AssetPath;
    ///
    /// let asset = |path| AssetPath::of(&PackagePath::new(path).ok()?);
    /// let css = asset("assets/css/site.css").map(|path| path.media_type().name());
    /// assert_eq!(css, Some("text/css; charset=utf-8"));
    /// assert_eq!(asset("assets/page.html"), None);
    /// assert_eq!(asset("templates/page.html"), None);
    /// ```
    #[must_use]
    pub fn of(path: &PackagePath) -> Option<Self> {
        let asset = path.role() == Some(FileRole::Asset);
        MediaType::of_asset(path.as_str())
            .filter(|_| asset)
            .map(|_| Self(path.clone()))
    }

    /// Its path in the package.
    #[must_use]
    pub const fn path(&self) -> &PackagePath {
        &self.0
    }

    /// The type it is delivered as.
    #[must_use]
    pub fn media_type(&self) -> MediaType {
        MediaType::of_asset(self.0.as_str()).unwrap_or(MediaType::UNKNOWN)
    }

    /// Its path below `assets/`, as templates name it.
    #[must_use]
    pub fn name(&self) -> &str {
        self.0
            .as_str()
            .split_once('/')
            .map_or_default(|(_, name)| name)
    }
}

/// The assets of a theme, each with the version of its bytes, and whose it is if the theme has a parent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Assets(Merged<AssetPath, String>);

impl Assets {
    /// Those of the package with `files`.
    #[must_use]
    pub fn of(files: &FileList) -> Self {
        let version = |digest: &Digest| digest.to_string().chars().take(VERSION).collect();
        let assets = files
            .iter()
            .filter_map(|(path, digest)| AssetPath::of(path).map(|path| (path, version(digest))));
        Self(Merged::alone(assets))
    }

    /// These assets of a child theme, and those of its `parent` that it does not have. An address changes
    /// exactly when the file does, whoever has it.
    #[must_use]
    pub fn over(&self, parent: &Self) -> Self {
        let all = |assets: &Self| -> Vec<_> {
            let assets = assets.0.iter();
            assets
                .map(|(path, version, _)| (path.clone(), version.clone()))
                .collect()
        };
        Self(merge(all(self), all(parent)))
    }

    /// Every asset, in the order of the paths, and whose it is.
    pub fn iter(&self) -> impl Iterator<Item = (&AssetPath, Origin)> {
        self.0.iter().map(|(path, _, origin)| (path, origin))
    }

    /// How many there are.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The asset that `request` asks for, the version that its address may name, and whose it is.
    #[must_use]
    pub fn at(&self, request: &RequestPath) -> Option<(AssetPath, &str, Origin)> {
        let segments = request.segments();
        let below = segments.first().is_some_and(|first| first == FOLDER);
        let path = (below && !request.ends_in_slash()).then(|| segments.join("/"));
        let path = AssetPath(path.and_then(|path| PackagePath::new(&path).ok())?);
        let (version, origin) = self.0.get(&path)?;
        Some((path, version.as_str(), origin))
    }

    /// The address of each on a site whose addresses begin with `base`, such as `/`, with its version:
    /// it changes when the file does.
    #[must_use]
    pub fn addresses(&self, base: &str) -> AssetAddresses {
        AssetAddresses::new(self.0.iter().map(|(path, version, _)| {
            let below = Address::of(path.0.as_str().split('/').map(str::to_owned).collect());
            let written = below.to_string();
            let written = written.trim_matches('/');
            let address = format!("{base}{written}?v={version}");
            (path.name().to_owned(), address)
        }))
    }
}

/// The address of each asset of a theme, by its path below `assets/`, such as `css/site.css`. Copies
/// share it.
///
/// ```
/// use domain::theme::AssetAddresses;
///
/// let assets = AssetAddresses::new([("site.css".to_owned(), "/assets/site.css?v=1".to_owned())]);
/// assert_eq!(assets.get("site.css"), Some("/assets/site.css?v=1"));
/// assert_eq!(assets.get("other.css"), None);
/// assert_eq!(AssetAddresses::none().get("site.css"), None);
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AssetAddresses(Option<Arc<BTreeMap<String, String>>>);

impl AssetAddresses {
    /// Those of `assets`: the path below `assets/`, and the address of each.
    #[must_use]
    pub fn new(assets: impl IntoIterator<Item = (String, String)>) -> Self {
        let assets: BTreeMap<_, _> = assets.into_iter().collect();
        Self(
            Some(assets)
                .filter(|assets| !assets.is_empty())
                .map(Arc::new),
        )
    }

    /// Those of a theme without assets.
    #[must_use]
    pub const fn none() -> &'static Self {
        static NONE: AssetAddresses = AssetAddresses(None);
        &NONE
    }

    /// The address of the asset at `path`, if the theme has it.
    #[must_use]
    pub fn get(&self, path: &str) -> Option<&str> {
        let assets = self.0.as_ref()?;
        assets.get(path).map(String::as_str)
    }
}
