//! The certificate that a server encrypts with: its ports, and the use cases that keep it valid
//! (specs/019-ingress-controller research R17 to R21).
//!
//! [`KeepOwn`] looks after files that the operator replaces, and [`KeepAutomatic`] obtains and renews
//! a certificate by itself. Each has one function, `step`, which does what is due and says when to
//! come back, so nothing here waits, and every rule can be tested with a clock that a test sets.

mod automatic;
mod error;
mod own;
mod ports;
mod tell;

pub use automatic::{KeepAutomatic, Places};
pub use error::{AuthorityError, CertificateError, OpenError};
pub use own::KeepOwn;
pub use ports::{CertificateAuthority, CertificateFiles, CertificateUse, Order, Proof, ProofWay};
pub use tell::{Event, Step};
