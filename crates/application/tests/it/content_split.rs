//! Contract tests of `split` (specs/009-posts-and-pages research R4).

use application::configuration::Position;
use application::content::{FrontMatterFormat, MAX_FRONT_MATTER, SplitError, split};
use application::repository::READ_LIMIT;
use proptest::prelude::*;

fn parts(text: &str) -> Result<(FrontMatterFormat, &str, &str), SplitError> {
    split(text.as_bytes()).map(|s| (s.format, s.front_matter, s.body))
}

#[test]
fn both_delimiters_open_and_close_front_matter() {
    assert_eq!(
        parts("+++\ntitle = \"a\"\n+++\nBody\n"),
        Ok((FrontMatterFormat::Toml, "title = \"a\"\n", "Body\n"))
    );
    assert_eq!(
        parts("---\ntitle: a\n---\nBody"),
        Ok((FrontMatterFormat::Yaml, "title: a\n", "Body"))
    );
    assert_eq!(parts("---\n---\n"), Ok((FrontMatterFormat::Yaml, "", "")));
    assert_eq!(parts("+++\n+++"), Ok((FrontMatterFormat::Toml, "", "")));
}

#[test]
fn line_endings_and_trailing_spaces_are_accepted_and_the_body_kept() {
    assert_eq!(
        parts("--- \r\ntitle: a\r\n---\t\r\nLine\r\n\r\n"),
        Ok((FrontMatterFormat::Yaml, "title: a\r\n", "Line\r\n\r\n"))
    );
}

#[test]
fn only_the_first_block_is_front_matter() {
    assert_eq!(
        parts("---\na: 1\n---\n---\nb: 2\n---\n"),
        Ok((FrontMatterFormat::Yaml, "a: 1\n", "---\nb: 2\n---\n"))
    );
    assert_eq!(
        parts("+++\na = 1\n---\n+++\n"),
        Ok((FrontMatterFormat::Toml, "a = 1\n---\n", ""))
    );
}

#[test]
fn front_matter_starts_on_line_two() {
    assert_eq!(split(b"---\n---\n").map(|s| s.first_line), Ok(2));
}

#[test]
fn missing_and_unclosed_front_matter_are_refused() {
    for text in [
        "",
        "title: a\n",
        " ---\n---\n",
        "----\n---\n",
        "Body\n---\n",
    ] {
        assert_eq!(parts(text), Err(SplitError::Missing), "{text:?}");
    }
    assert_eq!(
        parts("---\ntitle: a\n"),
        Err(SplitError::Unclosed {
            format: FrontMatterFormat::Yaml
        })
    );
    assert_eq!(
        parts("+++"),
        Err(SplitError::Unclosed {
            format: FrontMatterFormat::Toml
        })
    );
    assert_eq!(
        parts("+++\na = 1\n---\n"),
        Err(SplitError::Unclosed {
            format: FrontMatterFormat::Toml
        })
    );
}

#[test]
fn sizes_are_bounded_before_parsing() {
    let limit = usize::try_from(READ_LIMIT).unwrap();
    let mut large = b"---\n---\n".to_vec();
    large.resize(limit, b'a');
    assert!(split(&large).is_ok());
    large.push(b'a');
    assert_eq!(
        split(&large).err(),
        Some(SplitError::TooLarge { limit: READ_LIMIT })
    );

    let front = "a".repeat(MAX_FRONT_MATTER - 1) + "\n";
    assert!(parts(&format!("---\n{front}---\n")).is_ok());
    let over = format!("---\n{front}b\n---\n");
    assert_eq!(
        parts(&over),
        Err(SplitError::FrontMatterTooLarge {
            limit: MAX_FRONT_MATTER
        })
    );
    let unclosed = format!("---\n{front}b\n");
    assert_eq!(
        parts(&unclosed),
        Err(SplitError::FrontMatterTooLarge {
            limit: MAX_FRONT_MATTER
        })
    );
}

#[test]
fn encoding_is_checked() {
    assert_eq!(
        split(b"\xEF\xBB\xBF---\n---\n").err(),
        Some(SplitError::ByteOrderMark)
    );
    assert_eq!(
        split(b"---\na: \"\xC3\"\n---\n").err(),
        Some(SplitError::NotUtf8 {
            position: Position::new(2, 5)
        })
    );
}

#[test]
fn errors_explain_themselves() {
    let messages = [
        SplitError::TooLarge { limit: 1 }.to_string(),
        SplitError::ByteOrderMark.to_string(),
        SplitError::NotUtf8 {
            position: Position::new(1, 1),
        }
        .to_string(),
        SplitError::Missing.to_string(),
        SplitError::Unclosed {
            format: FrontMatterFormat::Yaml,
        }
        .to_string(),
        SplitError::FrontMatterTooLarge { limit: 1 }.to_string(),
    ];
    assert!(messages.iter().all(|m| !m.is_empty()));
    assert!(messages[3].contains("`+++`") && messages[3].contains("`---`"));
    assert!(messages[4].contains("`---`"));
}

proptest! {
    #[test]
    fn any_bytes_split_or_are_refused_and_the_parts_make_up_the_input(
        bytes in proptest::collection::vec(prop_oneof![
            Just(b'-'), Just(b'+'), Just(b'\n'), Just(b'\r'), Just(b' '), Just(b'a'), any::<u8>()
        ], 0..200)
    ) {
        if let Ok(parts) = split(&bytes) {
            let text = std::str::from_utf8(&bytes).unwrap();
            let opening = text.split_inclusive('\n').next().unwrap();
            let rest = &text[opening.len()..];
            prop_assert!(rest.starts_with(parts.front_matter));
            let after = &rest[parts.front_matter.len()..];
            prop_assert!(after.ends_with(parts.body));
            let closing = &after[..after.len() - parts.body.len()];
            prop_assert_eq!(
                closing.trim_end_matches(['\n', '\r']).trim_end_matches([' ', '\t']),
                parts.format.delimiter()
            );
            prop_assert_eq!(
                opening.trim_end_matches(['\n', '\r']).trim_end_matches([' ', '\t']),
                parts.format.delimiter()
            );
        }
    }
}
