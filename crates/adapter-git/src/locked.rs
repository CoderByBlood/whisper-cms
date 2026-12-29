//! Files that are locked for as long as something is done.

use std::fs::{File, TryLockError};
use std::io;
use std::ops::{Deref, DerefMut};

/// A file that this process has locked, until this is dropped.
///
/// The lock is given back by itself then, not only by closing the file. A program that is started on another thread has
/// every open file for a moment, until it begins, and with it the lock: whoever asked for the lock in that moment was
/// told that somebody else is at work.
#[derive(Debug)]
pub struct Locked(File);

impl Locked {
    /// `file`, once nobody else has it locked. Blocks.
    pub fn wait_for(file: File) -> io::Result<Self> {
        file.lock().map(|()| Self(file))
    }

    /// `file`, or [`io::ErrorKind::WouldBlock`] if somebody else has it locked.
    pub fn at_once(file: File) -> io::Result<Self> {
        file.try_lock()
            .map_err(TryLockError::into)
            .map(|()| Self(file))
    }
}

impl Deref for Locked {
    type Target = File;

    fn deref(&self) -> &File {
        &self.0
    }
}

impl DerefMut for Locked {
    fn deref_mut(&mut self) -> &mut File {
        &mut self.0
    }
}

impl Drop for Locked {
    fn drop(&mut self) {
        // What cannot be given back is given back when the file is closed, right after this.
        let _ = self.0.unlock();
    }
}
