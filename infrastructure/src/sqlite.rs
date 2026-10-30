//! The SQLite database holding configuration and history.

mod documents;
mod history;
mod preferences;
mod repositories;
mod this_computer;

use std::path::Path;

use application::ports::repository::RepositoryError;
use sqlx::SqlitePool;
use sqlx::migrate::MigrateError;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};

/// The database, implementing every repository port.
#[derive(Debug, Clone)]
pub struct SqliteDatabase {
    pool: SqlitePool,
}

impl SqliteDatabase {
    /// Opens the database file, creating it if needed, and brings its schema up to date.
    pub async fn open(path: &Path) -> Result<Self, RepositoryError> {
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .connect_with(options)
            .await
            .or_repository_error()?;
        Self::migrated(pool).await
    }

    /// A database that only lives in memory, for tests.
    #[cfg(test)]
    pub(crate) async fn in_memory() -> Result<Self, RepositoryError> {
        let options = <SqliteConnectOptions as std::str::FromStr>::from_str("sqlite::memory:")
            .or_repository_error()?
            .foreign_keys(true);
        // Every connection would see its own empty database, so exactly one stays open for good.
        let pool = SqlitePoolOptions::new()
            .min_connections(1)
            .max_connections(1)
            .idle_timeout(None)
            .max_lifetime(None)
            .connect_with(options)
            .await
            .or_repository_error()?;
        Self::migrated(pool).await
    }

    async fn migrated(pool: SqlitePool) -> Result<Self, RepositoryError> {
        sqlx::migrate!("./migrations")
            .run(&pool)
            .await
            .or_repository_error()?;
        Ok(Self { pool })
    }
}

/// Turns errors of the database libraries into the port's error.
trait IntoRepositoryError {
    fn into_repository_error(self) -> RepositoryError;
}

impl IntoRepositoryError for sqlx::Error {
    fn into_repository_error(self) -> RepositoryError {
        match self {
            sqlx::Error::Decode(_) | sqlx::Error::ColumnDecode { .. } => {
                RepositoryError::Corrupt(self.to_string())
            }
            other => RepositoryError::Unavailable(other.to_string()),
        }
    }
}

impl IntoRepositoryError for MigrateError {
    fn into_repository_error(self) -> RepositoryError {
        RepositoryError::Unavailable(self.to_string())
    }
}

impl IntoRepositoryError for serde_json::Error {
    fn into_repository_error(self) -> RepositoryError {
        RepositoryError::Corrupt(self.to_string())
    }
}

/// Turns a database library result into one with the port's error.
trait OrRepositoryError<T> {
    fn or_repository_error(self) -> Result<T, RepositoryError>;
}

impl<T, E: IntoRepositoryError> OrRepositoryError<T> for Result<T, E> {
    fn or_repository_error(self) -> Result<T, RepositoryError> {
        self.map_err(IntoRepositoryError::into_repository_error)
    }
}
