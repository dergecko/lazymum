//! The window's texts in the chosen language, from the Fluent files in `ui/locales`.

use api::views::LanguageView;
use fluent_bundle::{FluentArgs, FluentBundle, FluentResource, FluentValue};
use unic_langid::LanguageIdentifier;

const ENGLISH: &str = include_str!("../locales/en.ftl");
const GERMAN: &str = include_str!("../locales/de.ftl");

/// The language a code like `de`, `de-DE` or `de_AT` stands for, if the window can be shown in it.
pub fn language_for_code(code: &str) -> Option<LanguageView> {
    let primary = code.split(['-', '_']).next()?.to_lowercase();
    match primary.as_str() {
        "en" => Some(LanguageView::English),
        "de" => Some(LanguageView::German),
        _ => None,
    }
}

/// The computer's language if the window can be shown in it, otherwise English.
pub fn system_language() -> LanguageView {
    sys_locale::get_locale()
        .and_then(|locale| language_for_code(&locale))
        .unwrap_or_default()
}

/// The texts of one language.
pub struct Localization {
    language: LanguageView,
    bundle: FluentBundle<FluentResource>,
}

impl std::fmt::Debug for Localization {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Localization")
            .field("language", &self.language)
            .finish_non_exhaustive()
    }
}

impl Default for Localization {
    fn default() -> Self {
        Self::new(LanguageView::English)
    }
}

impl Localization {
    /// Loads the texts of `language`.
    pub fn new(language: LanguageView) -> Self {
        let (code, source) = match language {
            LanguageView::English => ("en", ENGLISH),
            LanguageView::German => ("de", GERMAN),
        };
        let identifier: LanguageIdentifier = code.parse().expect("the language codes are valid");
        let mut bundle = FluentBundle::new(vec![identifier]);
        // egui draws Unicode isolation marks around arguments as boxes.
        bundle.set_use_isolating(false);
        let resource =
            FluentResource::try_new(source.to_string()).expect("the translation files parse");
        bundle
            .add_resource(resource)
            .expect("the translation files have no duplicate keys");
        Self { language, bundle }
    }

    /// The language the texts are in.
    pub fn language(&self) -> LanguageView {
        self.language
    }

    /// The text for `key`, or the key itself if it is missing.
    pub fn text(&self, key: &str) -> String {
        self.text_with(key, &[])
    }

    /// The text for `key` with its arguments filled in, or the key itself if it is missing.
    pub fn text_with(&self, key: &str, arguments: &[(&str, FluentValue<'_>)]) -> String {
        let Some(pattern) = self
            .bundle
            .get_message(key)
            .and_then(|message| message.value())
        else {
            return key.to_string();
        };
        let mut fluent_arguments = FluentArgs::new();
        for (name, value) in arguments {
            fluent_arguments.set(*name, value.clone());
        }
        let mut errors = Vec::new();
        self.bundle
            .format_pattern(pattern, Some(&fluent_arguments), &mut errors)
            .into_owned()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;

    use super::*;

    /// Every quoted string in the user interface's code that looks like a key, e.g. `plan-backup-now`.
    fn keys_used_in_the_code() -> BTreeSet<String> {
        let mut keys = BTreeSet::new();
        let mut folders = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else if path.extension().is_some_and(|extension| extension == "rs") {
                    let source = std::fs::read_to_string(&path).unwrap();
                    keys.extend(
                        source
                            .split('"')
                            .skip(1)
                            .step_by(2)
                            .filter(|text| looks_like_a_key(text))
                            .map(str::to_string),
                    );
                }
            }
        }
        keys
    }

    fn looks_like_a_key(text: &str) -> bool {
        text.contains('-')
            && !text.starts_with('-')
            && !text.ends_with('-')
            && text
                .chars()
                .all(|character| character.is_ascii_lowercase() || character == '-')
    }

    /// The arguments each message uses, by key, read from a translation file.
    fn messages(source: &str) -> std::collections::BTreeMap<String, BTreeSet<String>> {
        let mut messages = std::collections::BTreeMap::new();
        let mut current: Option<String> = None;
        for line in source.lines() {
            if let Some((key, _)) = line.split_once(" =")
                && looks_like_a_key(key)
            {
                current = Some(key.to_string());
                messages.insert(key.to_string(), BTreeSet::new());
            } else if line.is_empty() || line.starts_with('#') {
                current = None;
            }
            if let Some(key) = &current {
                let arguments = line.split('$').skip(1).map(|rest| {
                    rest.chars()
                        .take_while(|character| {
                            character.is_ascii_alphanumeric() || *character == '_'
                        })
                        .collect::<String>()
                });
                messages.get_mut(key).unwrap().extend(arguments);
            }
        }
        messages
    }

    #[test]
    fn should_translate_every_message_with_the_same_arguments() {
        let english = messages(ENGLISH);
        let german = messages(GERMAN);

        assert_eq!(
            english.keys().collect::<Vec<_>>(),
            german.keys().collect::<Vec<_>>(),
            "both languages have the same keys"
        );
        for (key, arguments) in &english {
            assert_eq!(&german[key], arguments, "arguments of {key}");
        }
    }

    #[test]
    fn should_show_texts_in_the_chosen_language() {
        let german = Localization::new(LanguageView::German);

        assert_eq!(german.language(), LanguageView::German);
        assert_eq!(german.text("plan-backup-now"), "Jetzt sichern");
        assert_eq!(
            german.text_with("failed-files-more", &[("count", 1.into())]),
            "und 1 weitere Datei"
        );
    }

    #[test]
    fn should_have_an_english_text_for_every_key_the_code_uses() {
        let localization = Localization::default();

        let missing: Vec<String> = keys_used_in_the_code()
            .into_iter()
            .filter(|key| key != "no-such-key" && localization.text(key) == *key)
            .collect();

        assert_eq!(missing, Vec::<String>::new());
    }

    #[test_case::test_case("de", Some(LanguageView::German) ; "a plain code")]
    #[test_case::test_case("de-AT", Some(LanguageView::German) ; "a code with a region")]
    #[test_case::test_case("en_GB", Some(LanguageView::English) ; "a code with an underscore")]
    #[test_case::test_case("EN", Some(LanguageView::English) ; "upper case")]
    #[test_case::test_case("fr-FR", None ; "a language without translation")]
    fn should_find_the_language_of_a_code(code: &str, expected: Option<LanguageView>) {
        assert_eq!(language_for_code(code), expected);
    }

    #[test]
    fn should_fill_in_arguments_without_isolation_marks() {
        let localization = Localization::default();

        let text = localization.text_with("rejection-name-taken", &[("name", "Photos".into())]);

        assert_eq!(text, "The name Photos is already used.");
    }

    #[test]
    fn should_choose_the_plural_form_by_the_count() {
        let localization = Localization::default();

        let one = localization.text_with("failed-files-more", &[("count", 1.into())]);
        let several = localization.text_with("failed-files-more", &[("count", 3.into())]);

        assert_eq!(one, "and 1 more file");
        assert_eq!(several, "and 3 more files");
    }

    #[test]
    fn should_keep_leading_spaces_of_suffixes() {
        assert_eq!(
            Localization::default().text("group-suffix-source"),
            " (folders)"
        );
    }

    #[test]
    fn should_show_the_key_of_a_missing_text() {
        assert_eq!(Localization::default().text("no-such-key"), "no-such-key");
    }
}
