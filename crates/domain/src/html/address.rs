//! What an attribute's address is for, and which addresses that allows (FR-005).

use crate::content::LinkError;

/// What the browser does with the address in an attribute.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AddressUse {
    /// It goes there when the visitor chooses to, as with `href`.
    Link,
    /// It loads the address by itself, as with `src`.
    Load,
}

impl AddressUse {
    /// Whether a rendered item may hold `address` for this use. A link may lead to an anchor of
    /// the item (`#…`), an address on the site (`/…`), or an `https:`, `http:`, `mailto:`, or
    /// `tel:` address; what is loaded comes from the site or an `https:` address. No address may
    /// hold a user name, a password, a control character, a `\`, or outer whitespace, which
    /// browsers read in surprising ways.
    ///
    /// ```
    /// # use domain::html::AddressUse;
    /// assert!(AddressUse::Link.accepts("http://example.com/"));
    /// assert!(!AddressUse::Load.accepts("http://example.com/a.png"));
    /// assert!(!AddressUse::Link.accepts("javascript:alert(1)"));
    /// ```
    #[must_use]
    pub fn accepts(self, address: &str) -> bool {
        plain(address)
            && if address.starts_with('#') {
                self == Self::Link
            } else if address.starts_with('/') {
                !address.starts_with("//")
            } else {
                absolute(address, self).is_ok()
            }
    }
}

/// Whether `address` has only characters that every browser reads as they are written.
pub(crate) fn plain(address: &str) -> bool {
    address.trim() == address && !address.contains(|c: char| c.is_control() || c == '\\')
}

/// Checks a full address: its scheme for `used`, and that it holds no credentials.
pub(crate) fn absolute(address: &str, used: AddressUse) -> Result<(), LinkError> {
    let scheme = address.split(':').next().unwrap_or_default();
    match (scheme.to_ascii_lowercase().as_str(), used) {
        ("mailto" | "tel", AddressUse::Link) => return Ok(()),
        ("https", _) | ("http", AddressUse::Link) => {}
        ("http", AddressUse::Load) => return Err(LinkError::Insecure),
        _ => return Err(LinkError::Scheme),
    }
    match url::Url::parse(address) {
        Ok(url) if url.username().is_empty() && url.password().is_none() => Ok(()),
        Ok(_) => Err(LinkError::Credentials),
        Err(_) => Err(LinkError::Malformed),
    }
}

/// The addresses in a `srcset`, each with the size written after it, or `""`.
///
/// ```
/// use domain::html::candidates;
///
/// assert_eq!(
///     candidates("/a.png, /b,c.png 2x"),
///     [("/a.png", ""), ("/b,c.png", "2x")]
/// );
/// ```
#[must_use]
pub fn candidates(srcset: &str) -> Vec<(&str, &str)> {
    let mut found = Vec::new();
    let mut rest = srcset;
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == ',');
        if rest.is_empty() {
            return found;
        }
        let end = rest
            .find(|c: char| c.is_ascii_whitespace())
            .unwrap_or(rest.len());
        let (address, after) = rest.split_at(end);
        let alone = address.trim_end_matches(',');
        if alone.len() < address.len() {
            found.push((alone, ""));
            rest = after;
        } else {
            let (size, after) = after.split_once(',').unwrap_or((after, ""));
            found.push((address, size.trim()));
            rest = after;
        }
    }
}
