//! The suite of `PictureReader` against its fake, and against readers that break each rule, which the suite
//! must reject (specs/037-media-references contracts/library-api.md).

use application::media::PictureReader;
use domain::media::PictureSize;
use testkit::conformance::picture_reader::check;
use testkit::fakes::FakePictureReader;

#[test]
fn the_fake_passes() {
    assert_eq!(check(&FakePictureReader), Ok(()));
}

/// The rule that a [`Broken`] reader breaks.
#[derive(Clone, Copy, Debug)]
enum Rule {
    KnowsNone,
    Guesses,
    AnySize,
}

struct Broken(Rule);

impl PictureReader for Broken {
    fn size(&self, beginning: &[u8]) -> Option<PictureSize> {
        let found = FakePictureReader.size(beginning);
        match self.0 {
            Rule::KnowsNone => None,
            Rule::Guesses if beginning.len() > 8 => found.or(PictureSize::new(1, 1)),
            Rule::AnySize if beginning.starts_with(b"<svg") => PictureSize::new(1, 1),
            _ => found,
        }
    }
}

#[test]
fn a_reader_that_breaks_a_rule_is_rejected() {
    for (rule, message) in [
        (Rule::KnowsNone, "its size must be known"),
        (Rule::Guesses, "the size of the whole, or none"),
        (Rule::AnySize, "must have no size"),
    ] {
        let error = check(&Broken(rule)).unwrap_err();
        assert!(error.contains(message), "{rule:?}: {error}");
    }
}
