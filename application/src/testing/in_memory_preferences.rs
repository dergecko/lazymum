//! Preferences kept in memory.

use std::future::{Future, ready};
use std::sync::Mutex;

use domain::configuration::user_preferences::UserPreferences;

use crate::ports::preferences_repository::PreferencesRepository;
use crate::ports::repository::RepositoryError;

/// [`PreferencesRepository`] in memory, for tests.
#[derive(Debug, Default)]
pub struct InMemoryPreferences {
    preferences: Mutex<Option<UserPreferences>>,
}

impl PreferencesRepository for InMemoryPreferences {
    fn load(&self) -> impl Future<Output = Result<UserPreferences, RepositoryError>> + Send {
        ready(Ok(self
            .preferences
            .lock()
            .unwrap()
            .clone()
            .unwrap_or_default()))
    }

    fn save(
        &self,
        preferences: &UserPreferences,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send {
        *self.preferences.lock().unwrap() = Some(preferences.clone());
        ready(Ok(()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::preferences_repository_contract::check_preferences_repository_contract;

    #[tokio::test]
    async fn should_satisfy_the_preferences_repository_contract() {
        check_preferences_repository_contract(async || InMemoryPreferences::default()).await;
    }
}
