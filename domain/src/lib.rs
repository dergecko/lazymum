//! Core business logic: aggregates, value objects and domain rules. No I/O.

pub mod absolute_path;
pub mod computer;
pub mod configuration;
pub mod ids;
mod key_value_file;
pub mod name;
pub mod relative_path;
pub mod run;
pub mod snapshot;
pub mod usb;

#[cfg(test)]
mod test_support;
