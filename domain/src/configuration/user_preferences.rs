//! Choices the user makes for lazymum itself rather than for a backup plan.

/// A language the window can be shown in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Language {
    /// English.
    English,
    /// German.
    German,
}

/// What the user chose for lazymum itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UserPreferences {
    language: Option<Language>,
}

impl UserPreferences {
    /// The chosen language. `None` follows the system's language.
    pub fn language(&self) -> Option<Language> {
        self.language
    }

    /// Chooses a language, or `None` to follow the system's language.
    pub fn choose_language(&mut self, language: Option<Language>) {
        self.language = language;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_follow_the_system_language_until_one_is_chosen() {
        let mut preferences = UserPreferences::default();
        assert_eq!(preferences.language(), None);

        preferences.choose_language(Some(Language::German));
        assert_eq!(preferences.language(), Some(Language::German));

        preferences.choose_language(None);
        assert_eq!(preferences.language(), None);
    }
}
