//! Object and commit ids.

use std::fmt;

use crate::configuration::InvalidValue;

/// The id of a Git object: 20 bytes (SHA-1), written as 40 lowercase hexadecimal characters.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObjectId {
    bytes: [u8; 20],
    hex: String,
}

impl ObjectId {
    /// Checks an object id.
    ///
    /// ```
    /// use domain::repository::ObjectId;
    ///
    /// assert!(ObjectId::parse("4b825dc642cb6eb9a060e54bf8d69288fbee4904").is_ok());
    /// assert!(ObjectId::parse("4B825DC6").is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::ObjectId`] for anything but 40 lowercase hexadecimal characters.
    pub fn parse(value: &str) -> Result<Self, InvalidValue> {
        let well_formed = value.len() == 40
            && value
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if well_formed {
            let mut bytes = [0; 20];
            for (byte, pair) in bytes.iter_mut().zip(value.as_bytes().chunks(2)) {
                *byte = pair
                    .iter()
                    .fold(0, |high, digit| high << 4 | nibble(*digit));
            }
            Ok(Self {
                bytes,
                hex: value.to_owned(),
            })
        } else {
            Err(InvalidValue::ObjectId)
        }
    }

    /// The id with these bytes.
    ///
    /// ```
    /// use domain::repository::ObjectId;
    ///
    /// let id = ObjectId::from_bytes([0xab; 20]);
    /// assert_eq!(id.as_str(), "ab".repeat(20));
    /// assert_eq!(ObjectId::parse(id.as_str()), Ok(id));
    /// ```
    #[must_use]
    pub fn from_bytes(bytes: [u8; 20]) -> Self {
        let hex = bytes
            .iter()
            .fold(String::with_capacity(40), |mut hex, byte| {
                hex.push(char::from_digit(u32::from(byte >> 4), 16).unwrap_or('0'));
                hex.push(char::from_digit(u32::from(byte & 0x0f), 16).unwrap_or('0'));
                hex
            });
        Self { bytes, hex }
    }

    /// The id's bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 20] {
        &self.bytes
    }

    /// The id, as 40 hexadecimal characters.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.hex
    }

    /// The first 12 characters, for messages.
    #[must_use]
    pub fn short(&self) -> &str {
        self.hex.get(..12).unwrap_or(&self.hex)
    }
}

/// The value of a lowercase hexadecimal digit, already checked.
const fn nibble(digit: u8) -> u8 {
    if digit.is_ascii_digit() {
        digit - b'0'
    } else {
        digit - b'a' + 10
    }
}

impl fmt::Display for ObjectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.hex)
    }
}

/// The id of a commit.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CommitId(ObjectId);

impl CommitId {
    /// Checks a commit id, as [`ObjectId::parse`].
    ///
    /// # Errors
    ///
    /// [`InvalidValue::ObjectId`].
    pub fn parse(value: &str) -> Result<Self, InvalidValue> {
        ObjectId::parse(value).map(Self)
    }

    /// The commit id with these bytes.
    #[must_use]
    pub fn from_bytes(bytes: [u8; 20]) -> Self {
        Self(ObjectId::from_bytes(bytes))
    }

    /// The id's bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 20] {
        self.0.as_bytes()
    }

    /// The id.
    #[must_use]
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    /// The first 12 characters, for messages.
    #[must_use]
    pub fn short(&self) -> &str {
        self.0.short()
    }

    /// The commit's object id.
    #[must_use]
    pub const fn object(&self) -> &ObjectId {
        &self.0
    }
}

impl fmt::Display for CommitId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// The kind of a Git object.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ObjectKind {
    /// A commit.
    Commit,
    /// A tree: a directory listing.
    Tree,
    /// A blob: a file's content.
    Blob,
    /// An annotated tag.
    Tag,
}

impl ObjectKind {
    /// The kind's name, as Git spells it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Commit => "commit",
            Self::Tree => "tree",
            Self::Blob => "blob",
            Self::Tag => "tag",
        }
    }
}

impl fmt::Display for ObjectKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
