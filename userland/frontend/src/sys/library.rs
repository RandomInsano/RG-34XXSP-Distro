//! Shared libraries of C, opened while the program runs and never closed.
#![expect(unsafe_code, reason = "libraries of C cannot be checked")]

use std::ffi::{CStr, c_void};
use std::path::Path;

use libloading::{Error, Library, os::unix};

/// Opens the library for good: emulators leave threads and handlers behind that would outlive it.
pub(super) fn open(path: &Path) -> Result<&'static Library, Error> {
    open_with_handle(path).map(|(library, _)| library)
}

/// Opens it too, and gives the system's own handle for it, which other libraries of C ask for.
pub(super) fn open_with_handle(path: &Path) -> Result<(&'static Library, *mut c_void), Error> {
    // SAFETY: opening runs the library's own start-up code. The libraries come with the menus, from our builds.
    let library = unsafe { unix::Library::open(Some(path), unix::RTLD_NOW) }?;
    let handle = library.into_raw();
    // SAFETY: the handle is from the line above, and nothing else will close it.
    let library = unsafe { unix::Library::from_raw(handle) };
    Ok((Box::leak(Box::new(library.into())), handle))
}

/// Looks up a function. `F` has to be its type in the library's header: nothing checks that.
pub(super) fn function<F: Copy>(library: &'static Library, name: &CStr) -> Result<F, Error> {
    // SAFETY: every caller names a function with the type its header gives it, and the library is never closed.
    let symbol = unsafe { library.get::<F>(name) }?;
    Ok(*symbol)
}
