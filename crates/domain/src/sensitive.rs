//! Values that must never appear in telemetry or error messages (FR-010; docs/contributing/observability.md
//! "Sensitive values").

use std::fmt;

/// What a [`Sensitive`] value shows instead of itself.
pub const REDACTED: &str = "[redacted]";

/// A secret, credential, or personal datum. Every text form of it — `Display`, `Debug`, and so
/// every log field, span field, exported attribute, and error message built from those — is
/// exactly [`REDACTED`]. Code that needs the value asks for it with [`Sensitive::expose`] or
/// [`Sensitive::into_exposed`], which reviews can search for.
///
/// ```
/// use domain::{REDACTED, Sensitive};
///
/// let password = Sensitive::new("hunter2");
/// assert_eq!(format!("{password} {password:?}"), format!("{REDACTED} {REDACTED}"));
/// assert_eq!(*password.expose(), "hunter2");
/// ```
///
/// It cannot be compared, which would leak it through timing or through a test failure message:
///
/// ```compile_fail
/// let a = domain::Sensitive::new("x");
/// let _ = a == domain::Sensitive::new("x");
/// ```
///
/// Nor serialized, which would bypass the redaction:
///
/// ```compile_fail
/// fn send(_: &impl serde::Serialize) {}
/// send(&domain::Sensitive::new("x"));
/// ```
#[derive(Clone)]
pub struct Sensitive<T>(T);

impl<T> Sensitive<T> {
    /// Wraps `value`.
    #[must_use]
    pub const fn new(value: T) -> Self {
        Self(value)
    }

    /// The value itself. Use it only where the value must leave this wrapper, such as when
    /// sending a credential to the service it belongs to.
    #[must_use]
    pub const fn expose(&self) -> &T {
        &self.0
    }

    /// Unwraps the value, with the same caution as [`Sensitive::expose`].
    #[must_use]
    pub fn into_exposed(self) -> T {
        self.0
    }
}

impl<T> From<T> for Sensitive<T> {
    /// Wraps `value`.
    fn from(value: T) -> Self {
        Self(value)
    }
}

impl<T> fmt::Debug for Sensitive<T> {
    /// Writes [`REDACTED`], whatever the value and formatting options.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(REDACTED)
    }
}

impl<T> fmt::Display for Sensitive<T> {
    /// Writes [`REDACTED`], whatever the value and formatting options.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(REDACTED)
    }
}
