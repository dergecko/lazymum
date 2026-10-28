//! The marker in a plan folder: which plan it belongs to and what a new computer needs to set it up.

use std::num::NonZeroU8;

use crate::configuration::retention_policy::RetentionPolicy;
use crate::ids::{BackupPlanId, InvalidId};
use crate::key_value_file::{key_values, line, value_of};
use crate::name::Name;

const HEADER: &str = "lazymum-plan";
const CURRENT_VERSION: &str = "1";

/// Contents of a plan folder's marker file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanMarker {
    /// The plan whose snapshots are in the folder.
    pub plan_id: BackupPlanId,
    /// The plan's name, suggested when the plan is set up on another computer.
    pub plan_name: Option<Name>,
    /// How many versions the plan keeps, suggested like the name.
    pub retention_policy: Option<RetentionPolicy>,
}

/// Reasons a file is not a readable plan marker.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PlanMarkerError {
    /// The file doesn't start with the plan marker header.
    #[error("not a lazymum plan marker")]
    NotAPlanMarker,
    /// Written by a newer lazymum with a format this version can't read.
    #[error("plan marker format version `{0}` is not supported")]
    UnsupportedVersion(String),
    /// The `plan_id` line is missing.
    #[error("plan marker has no plan id")]
    MissingPlanId,
    /// The `plan_id` value is not an id.
    #[error(transparent)]
    InvalidPlanId(#[from] InvalidId),
}

impl PlanMarker {
    /// File contents in the current format.
    pub fn to_file_contents(&self) -> String {
        let mut contents = format!("{HEADER}\n{}", line("version", CURRENT_VERSION));
        contents.push_str(&line("plan_id", &self.plan_id.to_string()));
        if let Some(plan_name) = &self.plan_name {
            contents.push_str(&line("plan_name", plan_name.as_str()));
        }
        if let Some(retention_policy) = &self.retention_policy {
            contents.push_str(&line(
                "versions_to_keep",
                &retention_policy.versions_to_keep().to_string(),
            ));
        }
        contents
    }

    /// Reads file contents tolerantly. A missing or unreadable name or version count is left out.
    pub fn parse(file_contents: &str) -> Result<Self, PlanMarkerError> {
        let pairs = key_values(file_contents, HEADER).ok_or(PlanMarkerError::NotAPlanMarker)?;
        let version = value_of(&pairs, "version").unwrap_or_default();
        if version != CURRENT_VERSION {
            return Err(PlanMarkerError::UnsupportedVersion(version.to_string()));
        }
        let plan_id = value_of(&pairs, "plan_id")
            .ok_or(PlanMarkerError::MissingPlanId)?
            .parse()?;
        Ok(Self {
            plan_id,
            plan_name: value_of(&pairs, "plan_name").and_then(|name| Name::new(name).ok()),
            retention_policy: value_of(&pairs, "versions_to_keep")
                .and_then(|count| count.parse::<NonZeroU8>().ok())
                .map(RetentionPolicy::new),
        })
    }
}

#[cfg(test)]
mod tests {
    use test_case::test_case;
    use uuid::Uuid;

    use super::*;

    fn marker() -> PlanMarker {
        PlanMarker {
            plan_id: BackupPlanId::from_uuid(Uuid::from_u128(1)),
            plan_name: Some(Name::new("Family photos").unwrap()),
            retention_policy: Some(RetentionPolicy::new(NonZeroU8::new(3).unwrap())),
        }
    }

    #[test]
    fn should_write_the_plan_id_name_and_versions_to_keep() {
        assert_eq!(
            marker().to_file_contents(),
            "lazymum-plan\nversion=1\nplan_id=00000000-0000-0000-0000-000000000001\n\
             plan_name=Family photos\nversions_to_keep=3\n"
        );
    }

    #[test]
    fn should_read_back_what_it_writes() {
        assert_eq!(
            PlanMarker::parse(&marker().to_file_contents()),
            Ok(marker())
        );
    }

    #[test_case("plan_name=  \nversions_to_keep=0\n" ; "invalid values")]
    #[test_case("" ; "missing values")]
    fn should_leave_out_a_name_and_version_count_it_cannot_read(extra_lines: &str) {
        let contents = format!(
            "lazymum-plan\nversion=1\nplan_id=00000000-0000-0000-0000-000000000001\n{extra_lines}"
        );

        let marker = PlanMarker::parse(&contents).unwrap();

        assert_eq!(marker.plan_name, None);
        assert_eq!(marker.retention_policy, None);
    }

    #[test_case("" ; "an empty file")]
    #[test_case("00000000-0000-0000-0000-000000000001\n" ; "a bare id")]
    fn should_reject_files_that_are_not_plan_markers(file_contents: &str) {
        assert_eq!(
            PlanMarker::parse(file_contents),
            Err(PlanMarkerError::NotAPlanMarker)
        );
    }

    #[test]
    fn should_reject_a_newer_format() {
        assert_eq!(
            PlanMarker::parse("lazymum-plan\nversion=2\n"),
            Err(PlanMarkerError::UnsupportedVersion("2".to_string()))
        );
    }

    #[test]
    fn should_reject_a_marker_without_plan_id() {
        assert_eq!(
            PlanMarker::parse("lazymum-plan\nversion=1\n"),
            Err(PlanMarkerError::MissingPlanId)
        );
    }
}
