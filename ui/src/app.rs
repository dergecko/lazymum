//! The window: hands engine messages to the view model and draws the screens.

use std::path::PathBuf;
use std::sync::mpsc;

use eframe::egui;
use jiff::Timestamp;

use api::views::LanguageView;

use crate::connection::{Connection, Repainter};
use crate::localization::system_language;
use crate::theme;
use crate::view_model::ViewModel;
use crate::views::tiles::page;
use crate::views::{self, FolderKind, UserAction};
use crate::window_frame::{self, TITLE_BAR_HEIGHT};

/// Width of the sidebar with the sections.
const SIDEBAR_WIDTH: f32 = 256.0;
/// Widest the plans and drives get, so lines stay easy to read.
const PAGE_WIDTH: f32 = 900.0;
/// Widest the wizard gets, so its form stays easy to follow.
const WIZARD_WIDTH: f32 = 780.0;
/// Widest the history gets, enough for its columns.
const HISTORY_WIDTH: f32 = 1100.0;
/// Widest the settings get.
const SETTINGS_WIDTH: f32 = 720.0;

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
        theme::apply(&creation_context.egui_ctx);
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
        let Some(folder) = picked else {
            return;
        };
        let outgoing = match kind {
            FolderKind::SourceFolder => {
                if let Some(form) = self.view_model.open_form_mut() {
                    form.add_source_folder(folder);
                }
                Vec::new()
            }
            FolderKind::Destination => {
                if let Some(form) = self.view_model.open_form_mut() {
                    form.add_destination(folder);
                }
                Vec::new()
            }
            FolderKind::NewPlace => {
                self.view_model.start_adding_folder_place(folder);
                Vec::new()
            }
            FolderKind::MovePlace(id) => self.view_model.move_folder_place(id, folder),
            FolderKind::AdoptionPlace => self.view_model.look_in_folder(folder),
            FolderKind::AdoptionSource(index) => {
                if let Some(adoption) = self.view_model.adoption.as_mut() {
                    adoption.choose_folder(index, folder);
                }
                Vec::new()
            }
        };
        self.connection.send(outgoing);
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
            UserAction::OpenEditor(plan_id) => self.view_model.open_editor(plan_id),
            UserAction::CloseEditor => {
                self.view_model.close_editor();
                Vec::new()
            }
            UserAction::SaveEdit => self.view_model.save_edit(),
            UserAction::DeletePlan(plan_id) => self.view_model.delete_plan(plan_id),
            UserAction::OpenHistory(plan_id) => self.view_model.open_history(plan_id),
            UserAction::CloseHistory => {
                self.view_model.close_history();
                Vec::new()
            }
            UserAction::LoadOlderRuns => self.view_model.load_older_runs(),
            UserAction::ShowSection(section) => self.view_model.show_section(section),
            UserAction::RegisterDrive => self.view_model.register_drive(),
            UserAction::SavePlaceEdit => self.view_model.save_place_edit(),
            UserAction::DeletePlace(id) => self.view_model.delete_place(id),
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
            UserAction::SyncPlan(plan_id) => self.view_model.sync_plan(plan_id),
            UserAction::BackUpAnyway(plan_id) => self.view_model.back_up_anyway(plan_id),
            UserAction::CancelSyncQuestion(plan_id) => {
                self.view_model.cancel_sync_question(plan_id);
                Vec::new()
            }
            UserAction::DismissReplacedFiles(plan_id) => {
                self.view_model.dismiss_replaced_files(plan_id);
                Vec::new()
            }
            UserAction::OpenAdoption => self.view_model.open_adoption(),
            UserAction::CloseAdoption => {
                self.view_model.close_adoption();
                Vec::new()
            }
            UserAction::LookOnDrive(mount_path) => self.view_model.look_on_drive(mount_path),
            UserAction::ChoosePlanToAdopt(plan_id) => {
                self.view_model.choose_plan_to_adopt(plan_id);
                Vec::new()
            }
            UserAction::AdoptPlan => self.view_model.adopt_plan(),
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
        let window = ui.max_rect();
        window_frame::drag_area(ui, window);
        let sidebar = egui::Frame::new()
            .fill(theme::SIDEBAR)
            .inner_margin(egui::Margin::symmetric(16, 20));
        let mut actions = egui::Panel::left("sidebar")
            .frame(sidebar)
            .resizable(false)
            .exact_size(SIDEBAR_WIDTH)
            .show(ui, |ui| views::sidebar::show(ui, &self.view_model))
            .inner;
        let view_model = &mut self.view_model;
        let content = egui::Frame::new()
            .fill(theme::BACKGROUND)
            .inner_margin(egui::Margin {
                left: 40,
                right: 40,
                top: TITLE_BAR_HEIGHT as i8 + 8,
                bottom: 32,
            });
        let shown = egui::CentralPanel::default()
            .frame(content)
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| show_page(ui, view_model))
                    .inner
            })
            .inner;
        actions.extend(shown);
        window_frame::window_buttons(ui, window, &self.view_model.localization);
        window_frame::resize_edges(ui, window);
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

/// Draws the open screen, or the plans when none is open.
fn show_page(ui: &mut egui::Ui, view_model: &mut ViewModel) -> Vec<UserAction> {
    let localization = &view_model.localization;
    if let Some(wizard) = view_model.wizard.as_mut() {
        page(ui, WIZARD_WIDTH, |ui| {
            views::wizard::show(ui, wizard, localization)
        })
    } else if let Some(editor) = view_model.editor.as_mut() {
        page(ui, WIZARD_WIDTH, |ui| {
            views::plan_editor::show(ui, editor, localization)
        })
    } else if let Some(history) = &view_model.history {
        let rejection = view_model.rejection.as_ref();
        page(ui, HISTORY_WIDTH, |ui| {
            let places = view_model.places();
            views::history::show(
                ui,
                history,
                places,
                rejection,
                Timestamp::now(),
                localization,
            )
        })
    } else if let Some(adoption) = view_model.adoption.as_mut() {
        page(ui, WIZARD_WIDTH, |ui| {
            views::adoption::show(ui, adoption, Timestamp::now(), localization)
        })
    } else if let Some(screen) = view_model.places_screen.as_mut() {
        page(ui, PAGE_WIDTH, |ui| {
            views::places::show(ui, screen, localization)
        })
    } else if view_model.is_settings_open {
        page(ui, SETTINGS_WIDTH, |ui| {
            views::settings::show(
                ui,
                &view_model.preferences,
                view_model.rejection.as_ref(),
                localization,
            )
        })
    } else {
        page(ui, PAGE_WIDTH, |ui| {
            views::home::show(ui, view_model, Timestamp::now())
        })
    }
}
