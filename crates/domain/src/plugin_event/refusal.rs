//! Why an event is refused when it is emitted (contracts/host-interface.md *Results*).

/// The reason that a plugin gets for an event that is not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, thiserror::Error)]
pub enum EmitRefusal {
    /// It is not the JSON of an event.
    #[error("it is not written as an event is")]
    Malformed,
    /// The handler emitted as many as it may.
    #[error("a handler may emit at most 16 events")]
    TooMany,
    /// It, or one of its values, is too large.
    #[error("the data of an event may have at most 16 KiB, and each value 4 KiB")]
    TooLarge,
    /// The plugin does not declare such an event.
    #[error("the manifest of the plugin does not declare this event")]
    NotDeclared,
    /// Its values are not those that are declared.
    #[error("a value is missing, there twice, not declared, or of another type")]
    Values,
}

impl EmitRefusal {
    /// Every reason, in the order of the numbers.
    pub const ALL: &'static [Self] = &[
        Self::Malformed,
        Self::TooMany,
        Self::TooLarge,
        Self::NotDeclared,
        Self::Values,
    ];

    /// The number that the host function returns.
    #[must_use]
    pub const fn number(self) -> i32 {
        match self {
            Self::Malformed => 1,
            Self::TooMany => 2,
            Self::TooLarge => 3,
            Self::NotDeclared => 4,
            Self::Values => 5,
        }
    }

    /// The name in reports, metrics, and test files.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Malformed => "malformed",
            Self::TooMany => "too-many",
            Self::TooLarge => "too-large",
            Self::NotDeclared => "not-declared",
            Self::Values => "values",
        }
    }

    /// The reason named `name`.
    ///
    /// ```
    /// use domain::plugin_event::EmitRefusal;
    ///
    /// assert_eq!(EmitRefusal::named("values"), Some(EmitRefusal::Values));
    /// ```
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|one| one.as_str() == name)
    }
}
