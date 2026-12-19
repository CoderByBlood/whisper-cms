//! The signals that stop a server (specs/018-server-runtime research R11).

use std::future::poll_fn;
use std::io;
use std::task::{Context, Poll};

use crate::server::Stopper;

/// Ctrl+C, and what service managers send.
#[cfg(unix)]
#[derive(Debug)]
pub(crate) struct Signals {
    interrupt: tokio::signal::unix::Signal,
    terminate: tokio::signal::unix::Signal,
}

#[cfg(unix)]
impl Signals {
    /// Takes over the signals from now on. Needs a running runtime.
    pub(crate) fn new() -> io::Result<Self> {
        use tokio::signal::unix::{SignalKind, signal};
        signal(SignalKind::interrupt()).and_then(|interrupt| {
            signal(SignalKind::terminate()).map(|terminate| Self {
                interrupt,
                terminate,
            })
        })
    }

    /// Ready once for each signal. Every one is polled each time, so each wakes the task.
    fn poll(&mut self, context: &mut Context<'_>) -> Poll<()> {
        first([
            self.interrupt.poll_recv(context),
            self.terminate.poll_recv(context),
        ])
    }
}

/// Ctrl+C, Ctrl+Break, closing the console, and system shutdown.
#[cfg(windows)]
#[derive(Debug)]
pub(crate) struct Signals {
    interrupt: tokio::signal::windows::CtrlC,
    terminate: tokio::signal::windows::CtrlBreak,
    close: tokio::signal::windows::CtrlClose,
    shutdown: tokio::signal::windows::CtrlShutdown,
}

#[cfg(windows)]
impl Signals {
    /// Takes over the signals from now on. Needs a running runtime.
    pub(crate) fn new() -> io::Result<Self> {
        use tokio::signal::windows::{ctrl_break, ctrl_c, ctrl_close, ctrl_shutdown};
        ctrl_c().and_then(|interrupt| {
            ctrl_break().and_then(|terminate| {
                ctrl_close().and_then(|close| {
                    ctrl_shutdown().map(|shutdown| Self {
                        interrupt,
                        terminate,
                        close,
                        shutdown,
                    })
                })
            })
        })
    }

    /// Ready once for each signal. Every one is polled each time, so each wakes the task.
    fn poll(&mut self, context: &mut Context<'_>) -> Poll<()> {
        first([
            self.interrupt.poll_recv(context),
            self.terminate.poll_recv(context),
            self.close.poll_recv(context),
            self.shutdown.poll_recv(context),
        ])
    }
}

/// Ready if one of `signals` was received.
fn first<const N: usize>(signals: [Poll<Option<()>>; N]) -> Poll<()> {
    if signals.iter().any(Poll::is_ready) {
        Poll::Ready(())
    } else {
        Poll::Pending
    }
}

/// Asks the server of `stopper` to stop at each of `signals`, for as long as the runtime runs.
pub(crate) async fn stop_at(mut signals: Signals, stopper: Stopper) {
    loop {
        poll_fn(|context| signals.poll(context)).await;
        stopper.stop();
    }
}
