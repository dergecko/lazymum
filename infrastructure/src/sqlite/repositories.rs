//! The repository ports, implemented on the document tables.

use std::future::Future;

use application::ports::repository::{Aggregate, Repository, RepositoryError};
use domain::configuration::source_group::SourceGroup;

use super::documents::{Document, SourceGroupDocument};
use super::{IntoRepositoryError, SqliteDatabase};

/// Implements [`Repository`] for an aggregate stored as a document, given the table's statements.
///
/// The statements are literals so sqlx checks them against the schema at compile time.
macro_rules! document_repository {
    (
        $aggregate:ty,
        $document:ty,
        find: $find:literal,
        list: $list:literal,
        save: $save:literal,
        delete: $delete:literal $(,)?
    ) => {
        impl Repository<$aggregate> for SqliteDatabase {
            fn save(
                &self,
                aggregate: &$aggregate,
            ) -> impl Future<Output = Result<(), RepositoryError>> + Send {
                let id = Aggregate::id(aggregate).to_string();
                let document = serde_json::to_string(&<$document>::from_aggregate(aggregate));
                async move {
                    let document = document.map_err(IntoRepositoryError::into_repository_error)?;
                    sqlx::query!($save, id, document)
                        .execute(&self.pool)
                        .await
                        .map_err(IntoRepositoryError::into_repository_error)?;
                    Ok(())
                }
            }

            fn find(
                &self,
                id: <$aggregate as Aggregate>::Id,
            ) -> impl Future<Output = Result<Option<$aggregate>, RepositoryError>> + Send {
                let id = id.to_string();
                async move {
                    let document = sqlx::query_scalar!($find, id)
                        .fetch_optional(&self.pool)
                        .await
                        .map_err(IntoRepositoryError::into_repository_error)?;
                    document
                        .map(|document| read_document::<$document>(&document))
                        .transpose()
                }
            }

            fn list(
                &self,
            ) -> impl Future<Output = Result<Vec<$aggregate>, RepositoryError>> + Send {
                async move {
                    let documents = sqlx::query_scalar!($list)
                        .fetch_all(&self.pool)
                        .await
                        .map_err(IntoRepositoryError::into_repository_error)?;
                    documents
                        .iter()
                        .map(|document| read_document::<$document>(document))
                        .collect()
                }
            }

            fn delete(
                &self,
                id: <$aggregate as Aggregate>::Id,
            ) -> impl Future<Output = Result<(), RepositoryError>> + Send {
                let id = id.to_string();
                async move {
                    sqlx::query!($delete, id)
                        .execute(&self.pool)
                        .await
                        .map_err(IntoRepositoryError::into_repository_error)?;
                    Ok(())
                }
            }
        }
    };
}

/// Parses a stored document and rebuilds the aggregate through the domain's rules.
fn read_document<D: Document>(text: &str) -> Result<D::Aggregate, RepositoryError> {
    let document: D =
        serde_json::from_str(text).map_err(IntoRepositoryError::into_repository_error)?;
    document.into_aggregate().map_err(RepositoryError::Corrupt)
}

document_repository!(
    SourceGroup,
    SourceGroupDocument,
    find: "SELECT document FROM source_groups WHERE id = ?",
    list: "SELECT document FROM source_groups",
    save: "INSERT INTO source_groups (id, document) VALUES (?, ?)
           ON CONFLICT (id) DO UPDATE SET document = excluded.document",
    delete: "DELETE FROM source_groups WHERE id = ?",
);

#[cfg(test)]
mod tests {
    use application::testing::paths::absolute_path;
    use application::testing::repository_contract::check_repository_contract;
    use domain::ids::SourceGroupId;
    use domain::name::Name;
    use uuid::Uuid;

    use super::*;

    async fn database() -> SqliteDatabase {
        SqliteDatabase::in_memory().await.unwrap()
    }

    fn source_group(id: u128, name: &str, folder: &str) -> SourceGroup {
        SourceGroup::new(
            SourceGroupId::from_uuid(Uuid::from_u128(id)),
            Name::new(name).unwrap(),
            vec![absolute_path(folder)],
        )
        .unwrap()
    }

    #[tokio::test]
    async fn should_satisfy_the_repository_contract_for_source_groups() {
        check_repository_contract(
            database,
            source_group(1, "Documents", "/home/anna/documents"),
            source_group(2, "Photos", "/home/anna/photos"),
            source_group(1, "Documents renamed", "/home/anna/papers"),
        )
        .await;
    }
}
