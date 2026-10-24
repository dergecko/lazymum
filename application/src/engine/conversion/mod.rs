//! Conversions between `api` messages and domain types at the engine's boundary.
//!
//! The layers never share types, so every value crossing the boundary is converted here.

mod configuration;
mod history;
mod rejection;
mod schedule;

use api::ids as api_ids;
use api::messages::RejectionReason;
use domain::ids as domain_ids;

/// Turns a domain value into what the user interface shows.
pub(crate) trait ToView {
    type View;

    fn to_view(&self) -> Self::View;
}

/// Turns user input into a domain value, rejecting what the domain doesn't allow.
pub(crate) trait TryIntoDomain {
    type Domain;

    fn try_into_domain(self) -> Result<Self::Domain, RejectionReason>;
}

/// Turns input that is always valid, like an id, into its domain value.
pub(crate) trait IntoDomain {
    type Domain;

    fn into_domain(self) -> Self::Domain;
}

/// Turns an error into the reason the engine reports to the user interface.
pub(crate) trait IntoRejection {
    fn into_rejection(self) -> RejectionReason;
}

macro_rules! convert_id {
    ($id:ident) => {
        impl IntoDomain for api_ids::$id {
            type Domain = domain_ids::$id;

            fn into_domain(self) -> Self::Domain {
                domain_ids::$id::from_uuid(self.0)
            }
        }

        impl ToView for domain_ids::$id {
            type View = api_ids::$id;

            fn to_view(&self) -> Self::View {
                api_ids::$id(self.as_uuid())
            }
        }
    };
}

convert_id!(SourceGroupId);

convert_id!(DestinationGroupId);

convert_id!(BackupPlanId);

convert_id!(DeviceId);

convert_id!(ExecutionRecordId);

impl<T: TryIntoDomain> TryIntoDomain for Vec<T> {
    type Domain = Vec<T::Domain>;

    fn try_into_domain(self) -> Result<Self::Domain, RejectionReason> {
        self.into_iter()
            .map(TryIntoDomain::try_into_domain)
            .collect()
    }
}

impl<T: ToView> ToView for [T] {
    type View = Vec<T::View>;

    fn to_view(&self) -> Self::View {
        self.iter().map(ToView::to_view).collect()
    }
}

/// Paths valid on every platform for the conversion tests.
#[cfg(test)]
mod test_support {
    use std::path::PathBuf;

    use domain::absolute_path::AbsolutePath;

    pub(super) fn path(unix_style_path: &str) -> PathBuf {
        if cfg!(windows) {
            PathBuf::from(format!("C:{unix_style_path}"))
        } else {
            PathBuf::from(unix_style_path)
        }
    }

    pub(super) fn absolute_path(unix_style_path: &str) -> AbsolutePath {
        AbsolutePath::new(path(unix_style_path)).unwrap()
    }
}
