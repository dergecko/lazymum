//! One plan's past runs, loaded page by page, newest first.

use api::ids::BackupPlanId;
use api::views::HistoryEntryView;

/// Runs asked for per page.
pub const HISTORY_PAGE_SIZE: u32 = 20;

/// The history screen of one plan.
#[derive(Debug, Clone, PartialEq)]
pub struct History {
    /// The plan whose runs are shown.
    pub plan_id: BackupPlanId,
    /// The plan's name for the heading.
    pub plan_name: String,
    entries: Vec<HistoryEntryView>,
    pages_loaded: u32,
    has_older_runs: bool,
    is_loading: bool,
}

impl History {
    /// The runs shown so far, newest first.
    pub fn entries(&self) -> &[HistoryEntryView] {
        &self.entries
    }

    /// Whether a page is on its way.
    pub fn is_loading(&self) -> bool {
        self.is_loading
    }

    /// Whether "Load older runs" does something.
    pub fn can_load_older_runs(&self) -> bool {
        self.has_older_runs && !self.is_loading
    }

    pub(crate) fn new(plan_id: BackupPlanId, plan_name: String) -> Self {
        Self {
            plan_id,
            plan_name,
            entries: Vec::new(),
            pages_loaded: 0,
            has_older_runs: true,
            is_loading: false,
        }
    }

    /// Marks the next page as asked for and returns its number.
    pub(crate) fn start_loading_next_page(&mut self) -> u32 {
        self.is_loading = true;
        self.pages_loaded
    }

    pub(crate) fn stop_loading(&mut self) {
        self.is_loading = false;
    }

    /// Appends a page. Runs finished meanwhile shift the pages, so entries already shown are skipped.
    pub(crate) fn receive_page(&mut self, page_number: u32, entries: Vec<HistoryEntryView>) {
        if page_number != self.pages_loaded {
            return;
        }
        self.has_older_runs = entries.len() == HISTORY_PAGE_SIZE as usize;
        for entry in entries {
            if !self.entries.iter().any(|shown| shown.id == entry.id) {
                self.entries.push(entry);
            }
        }
        self.pages_loaded += 1;
        self.is_loading = false;
    }

    /// Shows a run that just finished, replacing its entry from while it was running.
    pub(crate) fn add_finished_run(&mut self, entry: HistoryEntryView) {
        match self.entries.iter_mut().find(|shown| shown.id == entry.id) {
            Some(shown) => *shown = entry,
            None => self.entries.insert(0, entry),
        }
    }
}
