//! Per-document in-memory Undo/Redo history for CV editing sessions.
//!
//! Tracks snapshots of `(title, pii_header, body)` per document with a bounded
//! stack and smart coalescing for live typing inside the interactive PDF inline
//! editor so a continuous typing burst undoes as a single clean step.

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};

use crate::contracts::{CvDocument, DocumentId, PiiContactHeader, SanitizedCvBody};
use crate::ui::workspace::PreviewEditTarget;

/// Maximum number of undo steps retained per open document.
pub const MAX_HISTORY_DEPTH: usize = 100;

/// Consecutive live keystrokes in the same inline PDF slot within this window
/// coalesce into a single undo entry.
const INLINE_COALESCE_WINDOW: Duration = Duration::from_millis(1200);

/// Reversible document content snapshot (excludes version/timestamp metadata
/// so SQLite revision counters remain strictly monotonic across undo/redo).
#[derive(Debug, Clone, PartialEq)]
pub struct DocEditSnapshot {
    pub title: String,
    pub pii_header: PiiContactHeader,
    pub body: SanitizedCvBody,
}

impl DocEditSnapshot {
    pub fn from_doc(doc: &CvDocument) -> Self {
        Self {
            title: doc.title.clone(),
            pii_header: doc.pii_header.clone(),
            body: doc.body.clone(),
        }
    }

    pub fn apply_to_doc(&self, doc: &mut CvDocument) {
        doc.title = self.title.clone();
        doc.pii_header = self.pii_header.clone();
        doc.body = self.body.clone();
    }
}

/// Controls how a document mutation is recorded into [`DocumentHistory`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistoryCommit {
    /// Standard discrete edit (dialog save, toggle, add/delete, drag reorder, AI accept).
    Discrete,
    /// Live keystroke inside an inline PDF text slot (coalesces rapid edits on the same slot).
    CoalesceInline(PreviewEditTarget),
    /// Finalizing/normalizing an inline PDF text slot on blur or Enter.
    FinalizeInline(PreviewEditTarget),
}

#[derive(Debug, Clone)]
struct DocHistoryEntry {
    baseline: DocEditSnapshot,
    undo_stack: VecDeque<DocEditSnapshot>,
    redo_stack: Vec<DocEditSnapshot>,
    active_inline_target: Option<PreviewEditTarget>,
    last_inline_at: Option<Instant>,
}

impl DocHistoryEntry {
    fn new(doc: &CvDocument) -> Self {
        Self {
            baseline: DocEditSnapshot::from_doc(doc),
            undo_stack: VecDeque::new(),
            redo_stack: Vec::new(),
            active_inline_target: None,
            last_inline_at: None,
        }
    }

    fn push_undo(&mut self, snap: DocEditSnapshot) {
        if self.undo_stack.len() >= MAX_HISTORY_DEPTH {
            self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(snap);
    }
}

/// Per-document Undo/Redo manager stored in memory for the current session.
#[derive(Debug, Default)]
pub struct DocumentHistory {
    entries: HashMap<DocumentId, DocHistoryEntry>,
}

impl DocumentHistory {
    /// Seeds a baseline snapshot for `doc` if one has not yet been recorded.
    pub fn ensure_baseline(&mut self, doc: &CvDocument) {
        self.entries
            .entry(doc.id)
            .or_insert_with(|| DocHistoryEntry::new(doc));
    }

    /// Ends any active inline-typing coalesce group so subsequent edits on the
    /// same slot begin a fresh undo step.
    pub fn break_inline_group(&mut self, doc_id: DocumentId) {
        if let Some(entry) = self.entries.get_mut(&doc_id) {
            entry.active_inline_target = None;
            entry.last_inline_at = None;
        }
    }

    /// Records the current state of `doc` against its previous baseline.
    /// Returns `true` when the document content actually changed.
    pub fn record_commit(&mut self, doc: &CvDocument, commit: HistoryCommit) -> bool {
        self.record_commit_at(doc, commit, Instant::now())
    }

    pub(crate) fn record_commit_at(
        &mut self,
        doc: &CvDocument,
        commit: HistoryCommit,
        now: Instant,
    ) -> bool {
        let next = DocEditSnapshot::from_doc(doc);
        let Some(entry) = self.entries.get_mut(&doc.id) else {
            self.entries.insert(doc.id, DocHistoryEntry::new(doc));
            return false;
        };

        if entry.baseline == next {
            if matches!(
                commit,
                HistoryCommit::Discrete | HistoryCommit::FinalizeInline(_)
            ) {
                entry.active_inline_target = None;
                entry.last_inline_at = None;
            }
            return false;
        }

        match commit {
            HistoryCommit::CoalesceInline(target) => {
                let can_coalesce = entry.active_inline_target.as_ref() == Some(&target)
                    && entry
                        .last_inline_at
                        .is_some_and(|t| now.saturating_duration_since(t) <= INLINE_COALESCE_WINDOW)
                    && !entry.undo_stack.is_empty();
                if can_coalesce {
                    entry.baseline = next;
                    entry.last_inline_at = Some(now);
                    entry.redo_stack.clear();
                } else {
                    let prev = std::mem::replace(&mut entry.baseline, next);
                    entry.push_undo(prev);
                    entry.redo_stack.clear();
                    entry.active_inline_target = Some(target);
                    entry.last_inline_at = Some(now);
                }
            }
            HistoryCommit::FinalizeInline(target) => {
                if entry.active_inline_target.as_ref() == Some(&target)
                    && !entry.undo_stack.is_empty()
                {
                    entry.baseline = next;
                } else {
                    let prev = std::mem::replace(&mut entry.baseline, next);
                    entry.push_undo(prev);
                    entry.redo_stack.clear();
                }
                entry.active_inline_target = None;
                entry.last_inline_at = None;
            }
            HistoryCommit::Discrete => {
                let prev = std::mem::replace(&mut entry.baseline, next);
                entry.push_undo(prev);
                entry.redo_stack.clear();
                entry.active_inline_target = None;
                entry.last_inline_at = None;
            }
        }

        true
    }

    pub fn can_undo(&self, doc_id: DocumentId) -> bool {
        self.entries
            .get(&doc_id)
            .is_some_and(|e| !e.undo_stack.is_empty())
    }

    pub fn can_redo(&self, doc_id: DocumentId) -> bool {
        self.entries
            .get(&doc_id)
            .is_some_and(|e| !e.redo_stack.is_empty())
    }

    /// Restores the most recent prior snapshot onto `doc`, pushing its current
    /// state onto the redo stack.
    pub fn undo(&mut self, doc: &mut CvDocument) -> bool {
        let Some(entry) = self.entries.get_mut(&doc.id) else {
            return false;
        };
        let Some(previous) = entry.undo_stack.pop_back() else {
            return false;
        };
        let current = DocEditSnapshot::from_doc(doc);
        entry.redo_stack.push(current);
        previous.apply_to_doc(doc);
        entry.baseline = previous;
        entry.active_inline_target = None;
        entry.last_inline_at = None;
        true
    }

    /// Re-applies the most recently undone snapshot onto `doc`.
    pub fn redo(&mut self, doc: &mut CvDocument) -> bool {
        let Some(entry) = self.entries.get_mut(&doc.id) else {
            return false;
        };
        let Some(next) = entry.redo_stack.pop() else {
            return false;
        };
        let current = DocEditSnapshot::from_doc(doc);
        entry.push_undo(current);
        next.apply_to_doc(doc);
        entry.baseline = next;
        entry.active_inline_target = None;
        entry.last_inline_at = None;
        true
    }

    pub fn remove(&mut self, doc_id: DocumentId) {
        self.entries.remove(&doc_id);
    }

    pub fn retain_ids(&mut self, keep: &HashSet<DocumentId>) {
        self.entries.retain(|id, _| keep.contains(id));
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contracts::{CvLanguage, PiiContactHeader, SanitizedCvBody};

    fn sample_doc(title: &str) -> CvDocument {
        let mut doc = CvDocument::new_root(title);
        doc.pii_header = PiiContactHeader::starter_for_language(CvLanguage::English);
        doc.body = SanitizedCvBody::starter_for_language(CvLanguage::English);
        doc
    }

    #[::core::prelude::v1::test]
    fn discrete_edits_undo_redo_and_clear_redo_on_new_branch() {
        let mut history = DocumentHistory::default();
        let mut doc = sample_doc("Master v1");
        history.ensure_baseline(&doc);
        assert!(!history.can_undo(doc.id));
        assert!(!history.can_redo(doc.id));

        // Edit 1: rename
        doc.title = "Master v2".to_string();
        assert!(history.record_commit(&doc, HistoryCommit::Discrete));
        assert!(history.can_undo(doc.id));
        assert!(!history.can_redo(doc.id));

        // Edit 2: change full name & language
        doc.pii_header.full_name = "Alex Mercer".to_string();
        doc.body.language = CvLanguage::Arabic;
        assert!(history.record_commit(&doc, HistoryCommit::Discrete));

        // Undo edit 2
        assert!(history.undo(&mut doc));
        assert_eq!(doc.title, "Master v2");
        assert_eq!(doc.pii_header.full_name, "Your Full Name");
        assert_eq!(doc.body.language, CvLanguage::English);
        assert!(history.can_undo(doc.id));
        assert!(history.can_redo(doc.id));

        // Undo edit 1
        assert!(history.undo(&mut doc));
        assert_eq!(doc.title, "Master v1");
        assert!(!history.can_undo(doc.id));
        assert!(history.can_redo(doc.id));

        // Redo edit 1
        assert!(history.redo(&mut doc));
        assert_eq!(doc.title, "Master v2");
        assert!(history.can_redo(doc.id));

        // New edit after undo clears redo branch
        doc.title = "Master v3".to_string();
        assert!(history.record_commit(&doc, HistoryCommit::Discrete));
        assert!(!history.can_redo(doc.id));
        assert!(history.undo(&mut doc));
        assert_eq!(doc.title, "Master v2");
    }

    #[::core::prelude::v1::test]
    fn inline_typing_coalesces_within_window_and_splits_on_pause_or_blur() {
        let mut history = DocumentHistory::default();
        let mut doc = sample_doc("CV");
        history.ensure_baseline(&doc);

        let t0 = Instant::now();
        doc.pii_header.full_name = "J".to_string();
        assert!(history.record_commit_at(
            &doc,
            HistoryCommit::CoalesceInline(PreviewEditTarget::FullName),
            t0
        ));
        doc.pii_header.full_name = "Jo".to_string();
        assert!(history.record_commit_at(
            &doc,
            HistoryCommit::CoalesceInline(PreviewEditTarget::FullName),
            t0 + Duration::from_millis(200)
        ));
        doc.pii_header.full_name = "Jordan ".to_string();
        assert!(history.record_commit_at(
            &doc,
            HistoryCommit::CoalesceInline(PreviewEditTarget::FullName),
            t0 + Duration::from_millis(500)
        ));
        // Finalize trimming whitespace merges into the same undo step
        doc.pii_header.full_name = "Jordan".to_string();
        assert!(history.record_commit_at(
            &doc,
            HistoryCommit::FinalizeInline(PreviewEditTarget::FullName),
            t0 + Duration::from_millis(600)
        ));

        // Single undo restores the original pre-typing name
        assert!(history.undo(&mut doc));
        assert_eq!(doc.pii_header.full_name, "Your Full Name");
        assert!(!history.can_undo(doc.id));

        // Redo brings back the finalized text
        assert!(history.redo(&mut doc));
        assert_eq!(doc.pii_header.full_name, "Jordan");

        // Editing again after blur/pause starts a separate undo step
        doc.pii_header.full_name = "Jordan Blake".to_string();
        assert!(history.record_commit_at(
            &doc,
            HistoryCommit::CoalesceInline(PreviewEditTarget::FullName),
            t0 + Duration::from_secs(3)
        ));
        assert!(history.undo(&mut doc));
        assert_eq!(doc.pii_header.full_name, "Jordan");
    }

    #[::core::prelude::v1::test]
    fn histories_are_isolated_per_document_and_bounded_by_max_depth() {
        let mut history = DocumentHistory::default();
        let mut doc_a = sample_doc("Doc A");
        let mut doc_b = sample_doc("Doc B");
        history.ensure_baseline(&doc_a);
        history.ensure_baseline(&doc_b);

        for i in 1..=(MAX_HISTORY_DEPTH + 20) {
            doc_a.title = format!("Doc A v{i}");
            history.record_commit(&doc_a, HistoryCommit::Discrete);
        }
        doc_b.title = "Doc B edited".to_string();
        history.record_commit(&doc_b, HistoryCommit::Discrete);

        // Removing doc A leaves doc B intact
        let mut undo_count = 0usize;
        while history.undo(&mut doc_a) {
            undo_count += 1;
        }
        assert_eq!(undo_count, MAX_HISTORY_DEPTH);
        assert!(history.can_undo(doc_b.id));
        history.remove(doc_a.id);
        assert!(!history.can_undo(doc_a.id));
        assert!(!history.can_redo(doc_a.id));
        assert!(history.undo(&mut doc_b));
        assert_eq!(doc_b.title, "Doc B");
    }
}
