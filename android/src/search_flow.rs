//! Local search state for one navigation entry. Never persisted or sent to diagnostics.
use std::sync::atomic::{AtomicU64, Ordering};

// Page IDs must stay unique even when the signed-in UI is re-created in the same process.
pub(super) fn fresh_page_id() -> u64 {
    static ID: AtomicU64 = AtomicU64::new(1);
    ID.fetch_add(1, Ordering::Relaxed)
}

/// The exact visible input for an IME update: Slint inserts preedit at the
/// committed-text cursor, without including it in TextInput.text. Byte offsets
/// are UTF-8 positions; clamp malformed offsets to a valid boundary.
pub(super) fn compose_query(committed: &str, preedit: &str, cursor: i32) -> String {
    if preedit.is_empty() { return committed.to_owned(); }
    let mut at = (cursor.max(0) as usize).min(committed.len());
    while !committed.is_char_boundary(at) { at -= 1; }
    let mut visible = String::with_capacity(committed.len() + preedit.len());
    visible.push_str(&committed[..at]);
    visible.push_str(preedit);
    visible.push_str(&committed[at..]);
    visible
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Phase { #[default] Landing, Waiting, Running, Ready, Failed }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Mode { #[default] Live, Full }

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Request { pub(super) text: String, pub(super) mode: Mode }

#[derive(Debug, Default)]
pub(super) struct SearchFlow {
    // Store committed text separately from the visible query. Never write the
    // IME's preedit into the actual TextInput or remember it as a new draft.
    input: String,
    query: String,
    phase: Phase,
    mode: Mode,
    revision: u64,
    in_flight: Option<u64>,
    due: bool,
    pub(super) landing_failed: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Edit { Ignore, Landing, Schedule(u64), Dispatch(u64) }

impl SearchFlow {
    pub(super) fn input(&self) -> &str { &self.input }
    pub(super) fn can_retry(&self) -> bool { self.phase == Phase::Failed }
    pub(super) fn landing_finished(&mut self, ok: bool) -> bool {
        self.landing_failed = !ok;
        self.phase == Phase::Landing
    }

    pub(super) fn edit(&mut self, raw: String, submit: bool) -> Edit {
        self.edit_visible(raw.clone(), raw, submit)
    }

    pub(super) fn edit_visible(&mut self, committed: String, visible: String, submit: bool) -> Edit {
        let changed = self.query.trim() != visible.trim();
        self.input = committed;
        self.query = visible;
        if !changed {
            // Return/selection upgrades live suggestions to an immediate full
            // result; duplicate Enter after a successful full result is a no-op.
            if !submit || self.query.trim().is_empty() { return Edit::Ignore; }
            if self.mode == Mode::Full {
                if self.phase == Phase::Waiting { return Edit::Dispatch(self.revision); }
                if self.phase != Phase::Failed { return Edit::Ignore; }
            }
        }
        self.revision = self.revision.wrapping_add(1);
        self.due = false;
        if self.query.trim().is_empty() {
            self.phase = Phase::Landing;
            return Edit::Landing;
        }
        self.mode = if submit { Mode::Full } else { Mode::Live };
        self.phase = Phase::Waiting;
        if submit { Edit::Dispatch(self.revision) } else { Edit::Schedule(self.revision) }
    }

    /// Debounce expiry marks the current request due. At most one blocking
    /// catalog request per page may run at any time. Further edits replace
    /// queued work, never accumulate workers behind a slow connection.
    pub(super) fn begin(&mut self, ticket: u64) -> Option<Request> {
        if self.phase != Phase::Waiting || ticket != self.revision { return None; }
        self.due = true;
        if self.in_flight.is_some() { return None; }
        self.due = false;
        self.phase = Phase::Running;
        self.in_flight = Some(ticket);
        Some(Request { text: self.query.trim().to_owned(), mode: self.mode })
    }

    pub(super) fn finish(&mut self, ticket: u64, ok: bool) -> bool {
        if self.in_flight != Some(ticket) { return false; }
        self.in_flight = None;
        if self.phase != Phase::Running || ticket != self.revision { return false; }
        self.phase = if ok { Phase::Ready } else { Phase::Failed };
        true
    }

    /// When a stale request completes, run the newest already-due revision.
    /// If its debounce has not expired, the timer alone will dispatch it.
    pub(super) fn next_due(&self) -> Option<u64> {
        (self.phase == Phase::Waiting && self.due && self.in_flight.is_none()).then_some(self.revision)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Edit::*;
    fn ticket(edit: Edit) -> u64 { match edit { Schedule(t) | Dispatch(t) => t, _ => panic!("{edit:?}") } }
    fn check(request: Option<Request>, text: &str, mode: Mode) {
        assert_eq!(request, Some(Request { text: text.into(), mode }));
    }

    #[test]
    fn live_ime_preedit_preserves_committed_draft_and_unicode_cursor() {
        assert_eq!(compose_query("На Луне", "Солнце ", 5), "На Солнце Луне");
        assert_eq!(compose_query("Я", "а", 1), "аЯ");
        assert_eq!(compose_query("🎵", "новая", 100), "🎵новая");
        assert_eq!(compose_query("абв", "", -1), "абв");
        let mut f = SearchFlow::default();
        let t = ticket(f.edit_visible("".into(), "Вол".into(), false));
        assert_eq!(f.input(), "");
        check(f.begin(t), "Вол", Mode::Live);
        assert_eq!(f.edit("Вол".into(), false), Ignore); // IME commits same visible text
        assert_eq!(f.input(), "Вол");
        assert!(f.finish(t, true));
        let full = ticket(f.edit("Вол".into(), true));
        check(f.begin(full), "Вол", Mode::Full);
        assert!(f.finish(full, true));
        assert_eq!(f.edit("Вол ".into(), true), Ignore);
    }

    #[test]
    fn live_to_full_only_once_and_latest_wins() {
        let mut f = SearchFlow::default();
        let a = ticket(f.edit("А".into(), false)); check(f.begin(a), "А", Mode::Live);
        let b = ticket(f.edit("Б".into(), false)); assert!(f.begin(b).is_none());
        let a2 = ticket(f.edit("А".into(), true)); assert_ne!(a, a2);
        assert!(f.begin(a2).is_none());
        assert!(!f.finish(b, false)); // never began B
        assert!(!f.finish(a, true));
        assert_eq!(f.next_due(), Some(a2));
        check(f.begin(a2), "А", Mode::Full); assert!(f.begin(a2).is_none());
        assert!(f.finish(a2, true));
        assert_eq!(f.edit("А".into(), true), Ignore);
    }

    #[test]
    fn stale_completion_does_not_skip_unexpired_debounce() {
        let mut f = SearchFlow::default();
        let a = ticket(f.edit("А".into(), false)); check(f.begin(a), "А", Mode::Live);
        let b = ticket(f.edit("Б".into(), false));
        assert!(!f.finish(a, true)); assert_eq!(f.next_due(), None);
        check(f.begin(b), "Б", Mode::Live); assert!(f.finish(b, true));
    }

    #[test]
    fn clearing_and_editing_before_debounce_invalidates_timers_and_responses() {
        let mut f = SearchFlow::default();
        let a = ticket(f.edit("один".into(), false));
        let b = ticket(f.edit("два".into(), false));
        assert!(f.begin(a).is_none()); check(f.begin(b), "два", Mode::Live);
        assert_eq!(f.edit("  ".into(), false), Landing);
        assert_eq!(f.input(), "  "); assert!(!f.finish(b, true));
        assert_eq!(f.next_due(), None); assert_eq!(f.edit(String::new(), true), Ignore);
        assert!(f.landing_finished(false)); assert!(f.landing_failed);
    }

    #[test]
    fn late_landing_never_replaces_loading_results_or_query_error() {
        let mut f = SearchFlow::default();
        let t = ticket(f.edit("Лес".into(), false));
        assert!(!f.landing_finished(true)); check(f.begin(t), "Лес", Mode::Live);
        assert!(!f.landing_finished(false)); assert!(f.finish(t, false));
        assert!(!f.landing_finished(true)); assert!(f.can_retry());
        let next = ticket(f.edit("Лес".into(), true)); check(f.begin(next), "Лес", Mode::Full);
        assert!(f.finish(next, true)); assert!(!f.landing_finished(true));
        assert_eq!(f.edit(String::new(), false), Landing); assert!(f.landing_finished(true));
    }

    #[test]
    fn same_failed_full_query_can_be_retried_without_retyping() {
        let mut f = SearchFlow::default();
        let a = ticket(f.edit("Парк".into(), true)); check(f.begin(a), "Парк", Mode::Full);
        assert!(!f.can_retry()); assert!(f.finish(a, false)); assert!(f.can_retry());
        assert_eq!(f.edit("Парк ".into(), false), Ignore);
        let b = ticket(f.edit("Парк ".into(), true)); assert_ne!(a,b);
        assert!(!f.can_retry()); check(f.begin(b), "Парк", Mode::Full);
        assert!(f.finish(b, true)); assert_eq!(f.edit("Парк".into(), true), Ignore);
    }

    #[test]
    fn pages_and_recreated_ui_have_separate_identity_and_drafts() {
        assert_ne!(fresh_page_id(), fresh_page_id());
        let mut old = SearchFlow::default(); let new = SearchFlow::default();
        old.edit("Альбом".into(), false);
        assert_eq!(new.input(), ""); assert_eq!(old.input(), "Альбом");
    }
}
