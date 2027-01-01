//! Words for texts that are searched, as unevenly spread as those of a language.

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test helpers: a failure fails the test"
)]

/// How many words there are in all.
const VOCABULARY: f64 = 40_000.0;

/// The word that is the `rank`th most common, from 0, of two syllables or more.
pub fn word(rank: usize) -> String {
    const SYLLABLES: [&str; 40] = [
        "ba", "ce", "di", "fo", "gu", "ha", "je", "ki", "lo", "mu", "na", "pe", "ri", "so", "tu",
        "va", "we", "xi", "yo", "zu", "bra", "cle", "dri", "flo", "gru", "sha", "che", "spi",
        "sto", "tru", "lan", "ren", "min", "son", "tur", "kal", "mer", "vin", "pol", "sud",
    ];
    let mut rest = rank + SYLLABLES.len();
    let mut word = String::new();
    while rest > 0 {
        word.push_str(SYLLABLES[rest % SYLLABLES.len()]);
        rest /= SYLLABLES.len();
    }
    word
}

/// The next of a row of ranks that are as unevenly spread as words are in a text: each is about as many
/// times rarer as its number says.
pub fn rank(state: &mut u64) -> usize {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    let part = f64::from(u32::try_from(*state >> 32).unwrap()) / f64::from(u32::MAX);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "it is from 1 to the size of the vocabulary"
    )]
    let rank = VOCABULARY.powf(part) as usize;
    rank - 1
}
