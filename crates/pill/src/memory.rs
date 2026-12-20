//! Memory that's free again, given back to the system: the C library keeps it for the next time.

/// Takes a few milliseconds: once a card has closed, not while one is drawn.
#[cfg(target_env = "gnu")]
#[allow(unsafe_code)]
pub fn give_back() {
    // SAFETY: as glibc declares it (malloc.h). It takes a number and touches only what's free, from any thread.
    unsafe extern "C" {
        safe fn malloc_trim(pad: usize) -> std::ffi::c_int;
    }
    malloc_trim(0);
}

#[cfg(not(target_env = "gnu"))]
pub fn give_back() {}
