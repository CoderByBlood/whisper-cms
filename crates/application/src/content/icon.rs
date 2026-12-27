//! The icon of a site: whether a local one is what browsers and telephones need, and what visitors get of it
//! (specs/038-sitemaps-discovery research R14).

use std::path::Path;

use domain::discovery::SiteIcon;
use domain::media::{MediaReference, PictureSize};

use super::ContentFiles;
use super::check::read_problem;
use super::media::{Named, Wanted, not_there};
use super::media_files::MediaFolder;
use super::validate::SiteRules;
use crate::configuration::walk::shown;
use crate::configuration::{Position, Problem, ProblemCode};
use crate::media::PictureReader;

/// The setting that names it.
const SETTING: &str = "site.icon";

/// What every PNG begins with.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

/// How much of the picture is read: a PNG says its size at its very beginning.
const BEGINNING: usize = 1 << 10;

/// What to do about an icon that is none.
const NEEDED: &str = "name a square PNG in `media/` that is at least 512 pixels wide";

/// The size of the picture that begins with `beginning`; `None` if it is no PNG.
fn size(pictures: &impl PictureReader, beginning: &[u8]) -> Option<PictureSize> {
    let is_png = beginning.starts_with(PNG);
    pictures.size(beginning).filter(|_| is_png)
}

/// What is wrong with the picture `name` of `size` as an icon.
fn unfit(name: &str, size: Option<PictureSize>) -> Option<String> {
    let name = shown(name);
    let Some(size) = size else {
        return Some(format!("`{SETTING}` must be a PNG, and `{name}` is none"));
    };
    let (width, height) = (size.width(), size.height());
    let needed = if width != height {
        "square".to_owned()
    } else if width < SiteIcon::LEAST {
        format!("at least {} pixels wide", SiteIcon::LEAST)
    } else {
        return None;
    };
    Some(format!(
        "`{SETTING}` must be {needed}, and `{name}` has {width} by {height} pixels"
    ))
}

/// The problems of the icon that `rules` name in the site configuration `site`: a local one that is not in `folder`
/// or not what is needed, and one of a source that the site does not name. What is elsewhere is not looked at.
pub(super) fn wrong_icon(
    folder: &MediaFolder<'_, impl ContentFiles>,
    pictures: &impl PictureReader,
    rules: SiteRules<'_>,
    site: &Path,
) -> Vec<Problem> {
    let Some(icon) = rules.icon else {
        return Vec::new();
    };
    let named = Wanted::of(icon).map(|wanted| Named {
        wanted,
        at: Position::new(1, 1),
        in_front: true,
    });
    let missing = not_there(folder, rules.library, &mut None, site, named.as_slice());
    let place = { icon.file() }.and_then(|path| folder.place(path.as_str()));
    let is_named_so = { icon.media_type() }.is_some_and(|kind| kind.name() == "image/png");
    let from_file = place.and_then(|file| match folder.beginning(&file, BEGINNING) {
        Err(error) => Some(read_problem(&file, error).help(Some(NEEDED.to_owned()))),
        Ok(beginning) => {
            let pixels = size(pictures, &beginning.bytes).filter(|_| is_named_so);
            let message = unfit(&icon.to_string(), pixels)?;
            let problem = Problem::new(ProblemCode::WrongMedia, site, message);
            Some(problem.help(Some(NEEDED.to_owned())))
        }
    });
    let of_site = missing.into_iter().map(|problem| Problem {
        position: None,
        message: format!(
            "`{SETTING}` names `{}`: {}",
            shown(&icon.to_string()),
            problem.message
        ),
        ..problem
    });
    { of_site.chain(from_file) }
        .map(|problem| problem.setting(SETTING))
        .collect()
}

/// What visitors get of the icon that `rules` name, of the site in the folder `top` of `files`, whose content was
/// checked: `None` if it has none, or one of a source that cannot be used. Of a local one its size is read.
#[must_use]
pub fn site_icon(
    files: &impl ContentFiles,
    top: &Path,
    pictures: &impl PictureReader,
    rules: SiteRules<'_>,
) -> Option<SiteIcon> {
    let icon: &MediaReference = rules.icon?;
    let folder = MediaFolder::new(files, top, None);
    let place = { icon.file() }.and_then(|path| folder.place(path.as_str()));
    // Without its size it is an icon all the same.
    let beginning = place.and_then(|file| folder.beginning(&file, BEGINNING).ok());
    let size = beginning.and_then(|beginning| size(pictures, &beginning.bytes));
    let shown = rules.library.shown(icon, size, rules.base)?;
    Some(SiteIcon::new(shown, icon.media_type()))
}
