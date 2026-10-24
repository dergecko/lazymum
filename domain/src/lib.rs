//! Core business logic: aggregates, value objects and domain rules. No I/O.

pub mod absolute_path;
pub mod backup_plan;
pub mod change_plan;
pub mod destination_group;
pub mod execution_record;
pub mod file_metadata;
pub mod ids;
pub mod marker_file;
pub mod name;
pub mod progress;
pub mod relative_path;
pub mod resumption;
pub mod retention_policy;
pub mod retry_policy;
pub mod schedule;
pub mod snapshot;
pub mod source_group;
pub mod space_requirement;
pub mod usb_device;

#[cfg(test)]
mod test_support;
