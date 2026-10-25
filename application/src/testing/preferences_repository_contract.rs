//! Behavior every [`PreferencesRepository`] implementation must show, shared by fakes and real adapters.

use domain::configuration::user_preferences::{Language, UserPreferences};

use crate::ports::preferences_repository::PreferencesRepository;

/// Runs all contract checks, each on a fresh repository.
pub async fn check_preferences_repository_contract<R: PreferencesRepository>(
    create_repository: impl AsyncFn() -> R,
) {
    should_load_the_defaults_before_anything_is_saved(&create_repository().await).await;
    should_load_what_was_saved_last(&create_repository().await).await;
}

async fn should_load_the_defaults_before_anything_is_saved<R: PreferencesRepository>(
    repository: &R,
) {
    assert_eq!(repository.load().await.unwrap(), UserPreferences::default());
}

async fn should_load_what_was_saved_last<R: PreferencesRepository>(repository: &R) {
    let mut german = UserPreferences::default();
    german.choose_language(Some(Language::German));
    let mut english = UserPreferences::default();
    english.choose_language(Some(Language::English));

    repository.save(&german).await.unwrap();
    repository.save(&english).await.unwrap();

    assert_eq!(repository.load().await.unwrap(), english);
}
