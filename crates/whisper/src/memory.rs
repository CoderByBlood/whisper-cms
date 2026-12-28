//! Memory that is free goes back to the system (specs/039-live-content-updates research R20).
//!
//! On Linux the allocator of glibc keeps what a thread gave back for the next thread that uses the same part of the
//! memory. A start and each update have threads that need much and end soon, so a server would keep many times what it
//! uses. The allocators of other systems give it back by themselves, and there is nothing to do here.
#![cfg_attr(
    all(target_os = "linux", target_env = "gnu"),
    expect(
        unsafe_code,
        reason = "only the functions of glibc change how its allocator keeps memory"
    )
)]

#[cfg(all(target_os = "linux", target_env = "gnu"))]
mod glibc {
    use std::ffi::c_int;

    /// The parameter of `mallopt` for the size from which on a block is of its own: `M_MMAP_THRESHOLD` of `malloc.h`.
    pub const OWN_FROM: c_int = -3;

    // SAFETY: both are declared as `malloc.h` of glibc has them: `int mallopt(int, int)` and
    // `int malloc_trim(size_t)`. `malloc_trim` takes no pointer, may be called by several threads at once, and only
    // gives back pages that no allocation uses, so any call of it is sound.
    unsafe extern "C" {
        pub fn mallopt(parameter: c_int, value: c_int) -> c_int;
        pub safe fn malloc_trim(keep: usize) -> c_int;
    }
}

/// Has blocks from 128 KiB on go back at once when they are not needed any more. This is what glibc begins with; without
/// saying so, it raises that size to that of the largest block that was given back. For `main`, before there is another
/// thread.
pub fn begin() {
    // SAFETY: `mallopt` takes no pointer, and changes only a number that later allocations look at. It must not run at
    // the same time as another call that sets up the allocator, and there is no other thread yet.
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    let _ = unsafe { glibc::mallopt(glibc::OWN_FROM, 128 * 1024) };
}

/// Gives back what is free now, for whoever ends work that took much.
pub fn give_back() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    let _ = glibc::malloc_trim(0);
}
