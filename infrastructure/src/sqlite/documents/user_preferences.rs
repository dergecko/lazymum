//! The stored form of the user's preferences.

use domain::configuration::user_preferences::{Language, UserPreferences};
use serde::{Deserialize, Serialize};

use super::{CorruptDocument, Document};

#[derive(Serialize, Deserialize)]
enum LanguageDocument {
    English,
    German,
}

#[derive(Serialize, Deserialize)]
pub(in crate::sqlite) struct UserPreferencesDocument {
    language: Option<LanguageDocument>,
}

impl Document for UserPreferencesDocument {
    type Aggregate = UserPreferences;

    fn from_aggregate(preferences: &UserPreferences) -> Self {
        Self {
            language: preferences.language().map(|language| match language {
                Language::English => LanguageDocument::English,
                Language::German => LanguageDocument::German,
            }),
        }
    }

    fn into_aggregate(self) -> Result<UserPreferences, CorruptDocument> {
        let mut preferences = UserPreferences::default();
        preferences.choose_language(self.language.map(|language| match language {
            LanguageDocument::English => Language::English,
            LanguageDocument::German => Language::German,
        }));
        Ok(preferences)
    }
}
