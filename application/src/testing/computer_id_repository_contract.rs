//! Behavior every [`ComputerIdRepository`] implementation must show, shared by fakes and real adapters.

use domain::ids::ComputerId;
use uuid::Uuid;

use crate::ports::this_computer::ComputerIdRepository;

/// Runs all contract checks, each on a fresh repository.
pub async fn check_computer_id_repository_contract<R: ComputerIdRepository>(
    create_repository: impl AsyncFn() -> R,
) {
    should_have_no_id_before_one_is_saved(&create_repository().await).await;
    should_load_the_id_saved_last(&create_repository().await).await;
}

async fn should_have_no_id_before_one_is_saved<R: ComputerIdRepository>(repository: &R) {
    assert_eq!(repository.load().await.unwrap(), None);
}

async fn should_load_the_id_saved_last<R: ComputerIdRepository>(repository: &R) {
    let first = ComputerId::from_uuid(Uuid::from_u128(1));
    let second = ComputerId::from_uuid(Uuid::from_u128(2));

    repository.save(first).await.unwrap();
    repository.save(second).await.unwrap();

    assert_eq!(repository.load().await.unwrap(), Some(second));
}
