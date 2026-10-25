//! Storing the user's preferences for lazymum itself.

use std::future::Future;

use domain::configuration::user_preferences::UserPreferences;

use crate::ports::repository::RepositoryError;

/// Keeps the one set of user preferences.
pub trait PreferencesRepository: Send + Sync {
    /// The stored preferences, or the defaults when none are stored yet.
    fn load(&self) -> impl Future<Output = Result<UserPreferences, RepositoryError>> + Send;

    /// Stores the preferences, replacing the stored ones.
    fn save(
        &self,
        preferences: &UserPreferences,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
}
