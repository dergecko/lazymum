//! Conversions of the user's preferences.

use api::views::{LanguageView, PreferencesView};
use domain::configuration::user_preferences::{Language, UserPreferences};

use super::{IntoDomain, ToView};

impl ToView for UserPreferences {
    type View = PreferencesView;

    fn to_view(&self) -> PreferencesView {
        PreferencesView {
            language: self.language().map(|language| match language {
                Language::English => LanguageView::English,
                Language::German => LanguageView::German,
            }),
            // The operating system keeps this, so the engine asks it and fills it in.
            starts_with_computer: false,
        }
    }
}

impl IntoDomain for PreferencesView {
    type Domain = UserPreferences;

    fn into_domain(self) -> UserPreferences {
        let mut preferences = UserPreferences::default();
        preferences.choose_language(self.language.map(|language| match language {
            LanguageView::English => Language::English,
            LanguageView::German => Language::German,
        }));
        preferences
    }
}

#[cfg(test)]
mod tests {
    use test_case::test_case;

    use super::*;

    #[test_case(None ; "following the system")]
    #[test_case(Some(LanguageView::English) ; "english")]
    #[test_case(Some(LanguageView::German) ; "german")]
    fn should_convert_preferences_both_ways(language: Option<LanguageView>) {
        let view = PreferencesView {
            language,
            starts_with_computer: false,
        };

        assert_eq!(view.clone().into_domain().to_view(), view);
    }
}
