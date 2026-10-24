//! Paths and times that work the same on every platform, for tests.

use std::path::PathBuf;

use domain::absolute_path::AbsolutePath;
use jiff::Timestamp;

/// A `/`-separated path made absolute on every platform, with a `C:` drive on Windows.
pub fn path(unix_style_path: &str) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(format!("C:{unix_style_path}"))
    } else {
        PathBuf::from(unix_style_path)
    }
}

/// Like [`path`], as a domain [`AbsolutePath`].
pub fn absolute_path(unix_style_path: &str) -> AbsolutePath {
    AbsolutePath::new(path(unix_style_path)).unwrap()
}

/// A timestamp the given number of seconds after 2026-03-28T10:00:00Z.
pub fn at_second(second: i64) -> Timestamp {
    Timestamp::from_second(1_774_692_000 + second).unwrap()
}
