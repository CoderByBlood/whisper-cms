//! Writers for the diagnostics that `Telemetry` produces, shared by this crate's tests.

use std::io;
use std::sync::{Arc, Mutex, PoisonError};

use adapter_telemetry::{LogFilter, LogFormat, ServiceIdentity, TelemetrySettings};

/// A writer that keeps everything written to it.
#[derive(Clone, Default)]
pub struct Buffer(Arc<Mutex<Vec<u8>>>);

impl Buffer {
    /// Everything written so far, as text.
    pub fn text(&self) -> String {
        let bytes = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        String::from_utf8_lossy(&bytes).into_owned()
    }

    /// The non-empty lines written so far.
    pub fn lines(&self) -> Vec<String> {
        self.text()
            .lines()
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect()
    }
}

impl io::Write for Buffer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Settings with the given filter and format, no colour, and no export.
pub fn settings(filter: &str, format: LogFormat) -> Result<TelemetrySettings, String> {
    let filter: LogFilter = filter.parse().map_err(|e| format!("{e}"))?;
    Ok(TelemetrySettings::new(
        filter,
        format,
        false,
        ServiceIdentity::new("whisper-test", "0.0.0"),
    ))
}
