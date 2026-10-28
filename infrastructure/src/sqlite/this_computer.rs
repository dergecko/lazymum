//! This computer's id, stored in a single row.

use application::ports::repository::RepositoryError;
use application::ports::this_computer::ComputerIdRepository;
use domain::ids::ComputerId;

use super::{IntoRepositoryError, SqliteDatabase};

impl ComputerIdRepository for SqliteDatabase {
    async fn load(&self) -> Result<Option<ComputerId>, RepositoryError> {
        let stored = sqlx::query_scalar!("SELECT computer_id FROM this_computer WHERE id = 1")
            .fetch_optional(&self.pool)
            .await
            .map_err(IntoRepositoryError::into_repository_error)?;
        stored
            .map(|text| {
                text.parse().map_err(|error: domain::ids::InvalidId| {
                    RepositoryError::Corrupt(error.to_string())
                })
            })
            .transpose()
    }

    async fn save(&self, id: ComputerId) -> Result<(), RepositoryError> {
        let text = id.to_string();
        sqlx::query!(
            "INSERT INTO this_computer (id, computer_id) VALUES (1, ?)
             ON CONFLICT (id) DO UPDATE SET computer_id = excluded.computer_id",
            text
        )
        .execute(&self.pool)
        .await
        .map_err(IntoRepositoryError::into_repository_error)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use application::testing::computer_id_repository_contract::check_computer_id_repository_contract;

    use super::*;

    #[tokio::test]
    async fn should_satisfy_the_computer_id_repository_contract() {
        check_computer_id_repository_contract(async || SqliteDatabase::in_memory().await.unwrap())
            .await;
    }
}
