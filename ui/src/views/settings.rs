//! Settings for lazymum itself: starting with the computer and the language.

use api::messages::RejectionReason;
use api::views::{LanguageView, PreferencesView};
use eframe::egui;

use super::UserAction;
use crate::localization::Localization;
use crate::text::Describe;

/// Draws the settings and returns what the user changed.
pub(crate) fn show(
    ui: &mut egui::Ui,
    preferences: &PreferencesView,
    rejection: Option<&RejectionReason>,
    localization: &Localization,
) -> Vec<UserAction> {
    let mut actions = Vec::new();
    ui.horizontal(|ui| {
        ui.heading(localization.text("settings-heading"));
        if ui.button(localization.text("button-close")).clicked() {
            actions.push(UserAction::CloseSettings);
        }
    });
    if let Some(rejection) = rejection {
        ui.horizontal(|ui| {
            ui.colored_label(
                ui.visuals().error_fg_color,
                rejection.describe(localization),
            );
            if ui
                .small_button(localization.text("button-dismiss"))
                .clicked()
            {
                actions.push(UserAction::DismissRejection);
            }
        });
    }
    ui.add_space(8.0);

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
    ui.weak(localization.text("settings-starts-with-computer-explanation"));
    ui.add_space(12.0);

    ui.label(localization.text("settings-language"));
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
    actions
}
