//! The user's preferences, stored in a single row.

use std::future::Future;

use application::ports::preferences_repository::PreferencesRepository;
use application::ports::repository::RepositoryError;
use domain::configuration::user_preferences::UserPreferences;

use super::documents::{Document, UserPreferencesDocument};
use super::repositories::read_document;
use super::{IntoRepositoryError, SqliteDatabase};

impl PreferencesRepository for SqliteDatabase {
    async fn load(&self) -> Result<UserPreferences, RepositoryError> {
        let document = sqlx::query_scalar!("SELECT document FROM user_preferences WHERE id = 1")
            .fetch_optional(&self.pool)
            .await
            .map_err(IntoRepositoryError::into_repository_error)?;
        match document {
            Some(document) => read_document::<UserPreferencesDocument>(&document),
            None => Ok(UserPreferences::default()),
        }
    }

    fn save(
        &self,
        preferences: &UserPreferences,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send {
        let document = serde_json::to_string(&UserPreferencesDocument::from_aggregate(preferences));
        async move {
            let document = document.map_err(IntoRepositoryError::into_repository_error)?;
            sqlx::query!(
                "INSERT INTO user_preferences (id, document) VALUES (1, ?)
                 ON CONFLICT (id) DO UPDATE SET document = excluded.document",
                document
            )
            .execute(&self.pool)
            .await
            .map_err(IntoRepositoryError::into_repository_error)?;
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use application::testing::preferences_repository_contract::check_preferences_repository_contract;

    use super::*;

    #[tokio::test]
    async fn should_satisfy_the_preferences_repository_contract() {
        check_preferences_repository_contract(async || SqliteDatabase::in_memory().await.unwrap())
            .await;
    }
}
