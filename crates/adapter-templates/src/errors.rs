//! What a rendering ends in: the page, which stops at its limit, and why and where a rendering
//! failed (research R6, R10).

use std::io;

use domain::template::{RenderFailure, RenderReason, TemplateLimits, TemplateName};
use minijinja::{Error, ErrorKind};

use crate::Sources;
use crate::rewrite::position;

/// The least that a page grows by, so that an ordinary page grows a few times.
const FIRST: usize = 8 << 10;

/// The page being written after what a buffer held: it stops at [`TemplateLimits::OUTPUT`] bytes,
/// and the buffer grows no further than that for it. It is kept as bytes, and checked as UTF-8
/// once, when it ends.
pub(crate) struct Page {
    out: Vec<u8>,
    /// Where `out` may end.
    end: usize,
    /// Whether the page reached its limit.
    pub(crate) over: bool,
}

impl Page {
    /// A page appended to what `out` holds, which it takes until [`Page::end`].
    pub(crate) fn after(out: &mut String) -> Self {
        let out = std::mem::take(out).into_bytes();
        let end = out.len().saturating_add(TemplateLimits::OUTPUT);
        Self {
            out,
            end,
            over: false,
        }
    }

    /// Puts what was held and the page back into `out`. The engine writes whole pieces of text,
    /// so the page is UTF-8.
    pub(crate) fn end(self, out: &mut String) {
        *out = String::from_utf8(self.out).unwrap_or_default();
    }
}

impl io::Write for Page {
    /// The engine writes whole pieces of text, each of which is kept or refused.
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let needed = self.out.len().saturating_add(bytes.len());
        if needed > self.end {
            self.over = true;
            return Err(io::Error::other("the page is too large"));
        }
        if needed > self.out.capacity() {
            let wanted = self
                .out
                .capacity()
                .saturating_mul(2)
                .max(FIRST)
                .clamp(needed, self.end);
            self.out.reserve_exact(wanted - self.out.len());
        }
        self.out.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    /// The engine writes whole pieces of text, so there is nothing to retry.
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.write(bytes).map(drop)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Why and where a rendering of `name` stopped.
pub(crate) fn failure(
    sources: &Sources,
    name: &TemplateName,
    error: &Error,
    over: bool,
) -> RenderFailure {
    let chain: Vec<&Error> = std::iter::successors(Some(error), |error| {
        std::error::Error::source(*error).and_then(|source| source.downcast_ref::<Error>())
    })
    .collect();
    let reason = if over {
        RenderReason::TooLarge
    } else if chain
        .iter()
        .any(|error| error.kind() == ErrorKind::OutOfFuel)
    {
        RenderReason::TooMuchWork
    } else {
        RenderReason::WrongKind
    };
    // The innermost place that the engine knows: a span gives line and column; an instruction
    // without one gives its line, which the guard's additions never change, as they hold no line
    // breaks.
    let inner = chain.iter().rev().find_map(|error| {
        let source = error.name().and_then(|named| sources.get(named));
        source.map(|source| {
            let line = u32::try_from(error.line().unwrap_or_default()).unwrap_or(u32::MAX);
            let place = error.range().map_or((line, 0), |range| {
                position(&source.text, source.additions.original(range.start))
            });
            (source, place)
        })
    });
    let (template, original, (line, column)) = inner
        .map_or((name.clone(), false, (0, 0)), |(source, place)| {
            (source.name.clone(), source.original, place)
        });
    RenderFailure {
        reason,
        template,
        original,
        line,
        column,
    }
}
