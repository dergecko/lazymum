//! The window: hands engine messages to the view model and draws the screens.

use std::path::PathBuf;
use std::sync::mpsc;

use eframe::egui;
use jiff::Timestamp;

use api::views::LanguageView;

use crate::connection::{Connection, Repainter};
use crate::localization::system_language;
use crate::view_model::ViewModel;
use crate::views::{self, FolderKind, UserAction};

pub(crate) struct LazymumApp {
    connection: Connection,
    view_model: ViewModel,
    /// The open folder dialog, which runs on its own thread because it blocks until closed.
    folder_dialog: Option<(FolderKind, mpsc::Receiver<Option<PathBuf>>)>,
}

impl LazymumApp {
    pub(crate) fn new(
        creation_context: &eframe::CreationContext<'_>,
        connection: Connection,
        repainter: &Repainter,
        forced_language: Option<LanguageView>,
    ) -> Self {
        repainter.attach(creation_context.egui_ctx.clone());
        let (view_model, outgoing) = ViewModel::start(forced_language, system_language());
        connection.send(outgoing);
        Self {
            connection,
            view_model,
            folder_dialog: None,
        }
    }

    fn open_folder_dialog(&mut self, kind: FolderKind, context: &egui::Context) {
        if self.folder_dialog.is_some() {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        let context = context.clone();
        std::thread::spawn(move || {
            let _ = sender.send(rfd::FileDialog::new().pick_folder());
            context.request_repaint();
        });
        self.folder_dialog = Some((kind, receiver));
    }

    fn receive_picked_folder(&mut self) {
        let Some((kind, receiver)) = &self.folder_dialog else {
            return;
        };
        let picked = match receiver.try_recv() {
            Ok(picked) => picked,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => None,
        };
        let kind = *kind;
        self.folder_dialog = None;
        if let (Some(folder), Some(wizard)) = (picked, self.view_model.wizard.as_mut()) {
            match kind {
                FolderKind::SourceFolder => wizard.add_source_folder(folder),
                FolderKind::Destination => wizard.add_destination(folder),
            }
        }
    }

    fn apply(&mut self, action: UserAction, context: &egui::Context) {
        let outgoing = match action {
            UserAction::PressPlanButton(plan_id) => self.view_model.press_plan_button(plan_id),
            UserAction::StartOver(plan_id) => self.view_model.start_over(plan_id),
            UserAction::DismissRejection => {
                self.view_model.rejection = None;
                self.view_model.unopened_folder = None;
                Vec::new()
            }
            UserAction::OpenWizard => self.view_model.open_wizard(),
            UserAction::CloseWizard => {
                self.view_model.close_wizard();
                Vec::new()
            }
            UserAction::CreatePlan => self.view_model.create_plan(),
            UserAction::OpenHistory(plan_id) => self.view_model.open_history(plan_id),
            UserAction::CloseHistory => {
                self.view_model.close_history();
                Vec::new()
            }
            UserAction::LoadOlderRuns => self.view_model.load_older_runs(),
            UserAction::OpenDrives => self.view_model.open_drives(),
            UserAction::CloseDrives => {
                self.view_model.close_drives();
                Vec::new()
            }
            UserAction::RegisterDrive => self.view_model.register_drive(),
            UserAction::OpenSettings => {
                self.view_model.is_settings_open = true;
                Vec::new()
            }
            UserAction::CloseSettings => {
                self.view_model.is_settings_open = false;
                Vec::new()
            }
            UserAction::SetStartsWithComputer(starts_with_computer) => self
                .view_model
                .set_starts_with_computer(starts_with_computer),
            UserAction::ChooseLanguage(language) => self.view_model.choose_language(language),
            UserAction::SwitchLanguage => {
                let language = self.view_model.localization.language();
                self.view_model
                    .choose_language(Some(views::language::other_language(language)))
            }
            UserAction::OpenBackupFolder(plan_id) => self.view_model.open_backup_folder(plan_id),
            UserAction::CloseBackupFolders(plan_id) => {
                self.view_model.close_backup_folders(plan_id);
                Vec::new()
            }
            UserAction::OpenFolder(folder) => {
                self.view_model.open_folder(folder);
                Vec::new()
            }
            UserAction::PickFolder(kind) => {
                self.open_folder_dialog(kind, context);
                Vec::new()
            }
        };
        self.connection.send(outgoing);
    }
}

impl eframe::App for LazymumApp {
    fn logic(&mut self, _context: &egui::Context, _frame: &mut eframe::Frame) {
        let received: Vec<_> = self.connection.received().collect();
        for message in received {
            let follow_ups = self.view_model.receive(message);
            self.connection.send(follow_ups);
        }
        self.receive_picked_folder();
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let switches_language = egui::Panel::top("language")
            .show(ui, |ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    views::language::flag_button(ui, &self.view_model.localization)
                })
                .inner
            })
            .inner;
        if switches_language {
            self.apply(UserAction::SwitchLanguage, ui.ctx());
        }
        let view_model = &mut self.view_model;
        let actions = egui::CentralPanel::default()
            .show(ui, |ui| {
                if let Some(wizard) = view_model.wizard.as_mut() {
                    views::wizard::show(ui, wizard, &view_model.localization)
                } else if let Some(history) = &view_model.history {
                    let rejection = view_model.rejection.as_ref();
                    let localization = &view_model.localization;
                    views::history::show(ui, history, rejection, Timestamp::now(), localization)
                } else if let Some(drives) = view_model.drives.as_mut() {
                    views::drives::show(ui, drives, &view_model.localization)
                } else if view_model.is_settings_open {
                    views::settings::show(
                        ui,
                        &view_model.preferences,
                        view_model.rejection.as_ref(),
                        &view_model.localization,
                    )
                } else {
                    views::home::show(ui, view_model, Timestamp::now())
                }
            })
            .inner;
        let context = ui.ctx().clone();
        for action in actions {
            self.apply(action, &context);
        }
        if let Some(folder) = self.view_model.take_folder_to_open()
            && open::that_detached(&folder).is_err()
        {
            self.view_model.unopened_folder = Some(folder);
        }
    }
}
