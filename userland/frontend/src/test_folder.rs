//! A folder for tests that need files.
#![cfg(test)]

use std::fs;
use std::path::PathBuf;

/// An empty folder for one test, below the system's temporary folder.
pub(crate) fn test_folder(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("rg-front-{}-{name}", std::process::id()));
    crate::files::remove_folder(&path).unwrap();
    fs::create_dir_all(&path).unwrap();
    path
}
