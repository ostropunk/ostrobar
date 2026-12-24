//! Gives unused memory back to the system. The C library otherwise keeps it for later.

/// Takes a few milliseconds, so call it when a card has closed and not while something is drawn.
#[cfg(target_env = "gnu")]
#[allow(unsafe_code)]
pub fn free_unused_memory() {
    // SAFETY: the declaration matches glibc's in malloc.h. The function takes a number, only touches unused
    // memory, and can be called from any thread.
    unsafe extern "C" {
        safe fn malloc_trim(pad: usize) -> std::ffi::c_int;
    }
    malloc_trim(0);
}

#[cfg(not(target_env = "gnu"))]
pub fn free_unused_memory() {}
