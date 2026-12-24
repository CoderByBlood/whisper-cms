//! The ports that calls to services need (specs/028-outbound-network contracts/library-api.md).

use std::time::Instant;

use domain::service::{CallFailure, ServiceAnswer};

use super::Ready;

/// Makes calls to services.
pub trait ServiceCaller: Send + Sync + 'static {
    /// Makes the attempt `ready` once, and gives `done` what came of it: exactly once, and at the latest
    /// when the time of `ready` is over. It returns at once, and may call `done` before.
    ///
    /// The call is sent only to an address that the grant of `ready` permits, or, through a proxy, to a
    /// server that proved the name of the service.
    fn call(
        &self,
        ready: Ready,
        done: impl FnOnce(Result<ServiceAnswer, CallFailure>) + Send + 'static,
    );
}

/// What a server without services has: it reaches nobody.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoServices;

impl ServiceCaller for NoServices {
    fn call(
        &self,
        _: Ready,
        done: impl FnOnce(Result<ServiceAnswer, CallFailure>) + Send + 'static,
    ) {
        done(Err(CallFailure::NoConnection));
    }
}

/// The place that the handler of an endpoint takes of those that answer.
pub trait HandlerPlace {
    /// Gives the place back, does `wait`, and takes a place again. `None` if none is free until
    /// `until`; then the handler has none.
    fn without<R>(&mut self, until: Instant, wait: impl FnOnce() -> R) -> Option<R>;
}

/// The place of a handler that takes none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoPlace;

impl HandlerPlace for NoPlace {
    fn without<R>(&mut self, _: Instant, wait: impl FnOnce() -> R) -> Option<R> {
        Some(wait())
    }
}
