//! The window: hands engine messages to the view model and draws the screens.

use eframe::egui;

use crate::connection::{Connection, Repainter};
use crate::view_model::ViewModel;
use crate::views::{self, UserAction};

pub(crate) struct LazymumApp {
    connection: Connection,
    view_model: ViewModel,
}

impl LazymumApp {
    pub(crate) fn new(
        creation_context: &eframe::CreationContext<'_>,
        connection: Connection,
        repainter: &Repainter,
    ) -> Self {
        repainter.attach(creation_context.egui_ctx.clone());
        let (view_model, outgoing) = ViewModel::start();
        connection.send(outgoing);
        Self {
            connection,
            view_model,
        }
    }

    fn apply(&mut self, action: UserAction) {
        let outgoing = match action {
            UserAction::PressPlanButton(plan_id) => self.view_model.press_plan_button(plan_id),
            UserAction::StartOver(plan_id) => self.view_model.start_over(plan_id),
            UserAction::DismissRejection => {
                self.view_model.rejection = None;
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
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let actions = egui::CentralPanel::default()
            .show(ui, |ui| views::home::show(ui, &self.view_model))
            .inner;
        for action in actions {
            self.apply(action);
        }
    }
}
