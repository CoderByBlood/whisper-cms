//! Property tests of slugs and dates (specs/009-posts-and-pages data-model.md `Slug`,
//! `WrittenDate`): every suggestion is a valid slug, and printed forms read back equal.

use domain::content::{Slug, WrittenDate};
use proptest::prelude::*;

proptest! {
    #[test]
    fn every_suggestion_is_a_valid_slug(text in "\\PC{0,120}") {
        if let Some(slug) = Slug::suggest(&text) {
            prop_assert_eq!(Slug::new(slug.as_str()), Ok(slug.clone()));
        }
        if let Ok(slug) = Slug::new(text.clone()) {
            prop_assert_eq!(slug.as_str(), text.as_str());
            prop_assert_eq!(Slug::suggest(&text), Some(slug));
        }
    }

    #[test]
    fn written_dates_read_back_equal(
        y in 1i32..=9999, m in 1u8..=12, d in 1u8..=28, h in 0u8..24, mi in 0u8..60, s in 0u8..60,
        frac in proptest::option::of(0u32..1_000_000_000), offset in proptest::option::of(-1439i32..=1439),
        form in 0u8..3,
    ) {
        let day = format!("{y:04}-{m:02}-{d:02}");
        let time = format!("{h:02}:{mi:02}:{s:02}{}", frac.map_or(String::new(), |f| format!(".{f:09}")));
        let zone = offset.map_or("Z".to_owned(), |o| {
            let sign = if o < 0 { '-' } else { '+' };
            format!("{sign}{:02}:{:02}", o.abs() / 60, o.abs() % 60)
        });
        let text = match form {
            0 => day,
            1 => format!("{day}T{time}"),
            _ => format!("{day}T{time}{zone}"),
        };
        let written = WrittenDate::parse(&text);
        prop_assert!(written.is_ok(), "{}", text);
        if let Ok(written) = written {
            prop_assert_eq!(WrittenDate::parse(&written.to_string()), Ok(written));
        }
    }
}
