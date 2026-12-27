//! The small picture that stands for a site (specs/038-sitemaps-discovery research R14).

use crate::media::{MediaType, PictureSize, Shown};
use crate::template::Value;

/// The width that home screens of telephones want at least.
const TOUCH: u16 = 180;

/// The icon in one of its sizes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconSize {
    /// Where visitors get it.
    pub address: String,
    /// Its width in pixels, which is its height too, if it is known.
    pub width: Option<u16>,
}

/// The icon of a site, as visitors get it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SiteIcon {
    /// The picture that the owner named.
    pub original: IconSize,
    /// The type of that, if it is known.
    pub media_type: Option<MediaType>,
    /// Every size that there is, the narrowest first and the original last.
    pub sizes: Vec<IconSize>,
}

impl SiteIcon {
    /// The narrowest side in pixels that the picture of an icon may have.
    pub const LEAST: u16 = 512;

    /// The icon whose picture is `shown`, of `media_type`.
    ///
    /// ```
    /// use domain::discovery::SiteIcon;
    /// use domain::media::{PictureSize, Shown, Variant};
    ///
    /// let variant = |width: u16| Variant { address: format!("https://a.example/{width}"), width };
    /// let shown = Shown {
    ///     address: "/media/icon.png".to_owned(),
    ///     pixels: PictureSize::new(512, 512),
    ///     variants: vec![variant(32), variant(192), variant(256)],
    /// };
    /// let icon = SiteIcon::new(shown, None);
    /// assert_eq!(icon.sizes.len(), 4);
    /// assert_eq!(icon.touch(), "https://a.example/192");
    /// ```
    #[must_use]
    pub fn new(shown: Shown, media_type: Option<MediaType>) -> Self {
        let original = IconSize {
            address: shown.address,
            width: shown.pixels.map(PictureSize::width),
        };
        let variants = shown.variants.into_iter().map(|variant| IconSize {
            address: variant.address,
            width: Some(variant.width),
        });
        Self {
            sizes: variants.chain([original.clone()]).collect(),
            original,
            media_type,
        }
    }

    /// The address of the picture for the home screens of telephones: the narrowest that is wide enough, or the
    /// original.
    #[must_use]
    pub fn touch(&self) -> &str {
        let wide = |size: &&IconSize| size.width.is_some_and(|width| width >= TOUCH);
        let size = self.sizes.iter().find(wide).unwrap_or(&self.original);
        &size.address
    }

    /// The value `discovery.icon` of templates (contracts/host-interface.md).
    pub(super) fn value(&self) -> Value {
        let size = |size: &IconSize| {
            let width = size.width.map(|width| ("width", number(width)));
            let address = ("address", Value::text(&size.address));
            Value::fields([address].into_iter().chain(width))
        };
        let kind = { self.media_type }.map(|kind| ("type", Value::text(kind.name())));
        let width = { self.original.width }.map(|width| ("width", number(width)));
        let whole = [
            ("address", Value::text(&self.original.address)),
            ("sizes", Value::list(self.sizes.iter().map(size))),
            ("touch", Value::text(self.touch())),
        ];
        Value::fields(whole.into_iter().chain(kind).chain(width))
    }
}

/// `width` for templates.
fn number(width: u16) -> Value {
    Value::Integer(width.into())
}
