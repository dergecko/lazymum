//! Settings for lazymum itself: starting with the computer and the language.

use api::messages::RejectionReason;
use api::views::{LanguageView, PreferencesView};
use eframe::egui::{self, RichText};

use super::UserAction;
use super::home::problem_notice;
use super::tiles::{self, CARD_SPACING};
use crate::localization::Localization;
use crate::text::Describe;
use crate::theme;

/// Draws the settings and returns what the user changed.
pub(crate) fn show(
    ui: &mut egui::Ui,
    preferences: &PreferencesView,
    rejection: Option<&RejectionReason>,
    localization: &Localization,
) -> Vec<UserAction> {
    let mut actions = Vec::new();
    theme::page_header(
        ui,
        &localization.text("settings-heading"),
        &localization.text("settings-explanation"),
    );
    ui.add_space(24.0);
    if let Some(rejection) = rejection {
        if problem_notice(ui, &rejection.describe(localization), localization) {
            actions.push(UserAction::DismissRejection);
        }
        ui.add_space(CARD_SPACING);
    }
    tiles::full_width_card(ui, |ui| {
        ui.label(
            RichText::new(localization.text("settings-startup"))
                .size(theme::TITLE_SIZE)
                .strong(),
        );
        let mut starts_with_computer = preferences.starts_with_computer;
        if ui
            .checkbox(
                &mut starts_with_computer,
                localization.text("settings-starts-with-computer"),
            )
            .changed()
        {
            actions.push(UserAction::SetStartsWithComputer(starts_with_computer));
        }
        ui.label(
            RichText::new(localization.text("settings-starts-with-computer-explanation"))
                .size(14.0)
                .color(theme::MUTED_TEXT),
        );
        ui.separator();
        ui.label(
            RichText::new(localization.text("settings-language"))
                .size(theme::TITLE_SIZE)
                .strong(),
        );
        let choices = [
            (None, "settings-language-system"),
            (Some(LanguageView::English), "settings-language-english"),
            (Some(LanguageView::German), "settings-language-german"),
        ];
        for (language, key) in choices {
            if ui
                .radio(preferences.language == language, localization.text(key))
                .clicked()
                && preferences.language != language
            {
                actions.push(UserAction::ChooseLanguage(language));
            }
        }
    });
    actions
}
