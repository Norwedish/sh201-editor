//! The histories of the randomizer and the pattern editor (V2): their last
//! steps, with Undo and Redo. An undo or a redo is first written to the synth, and
//! only then recorded, so a write that fails leaves the history as it was.

use std::collections::VecDeque;

use serde::Serialize;

/// How many steps the history keeps.
pub const LIMIT: usize = 50;

/// The steps that can be undone, and those that can be redone.
#[derive(Debug, Clone)]
pub struct History<T> {
    done: VecDeque<T>,
    undone: Vec<T>,
    limit: usize,
}

/// What the window shows of the history.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryView {
    /// How many steps can be undone.
    pub undo: usize,
    /// How many steps can be redone.
    pub redo: usize,
}

impl<T> Default for History<T> {
    fn default() -> Self {
        Self::new(LIMIT)
    }
}

impl<T> History<T> {
    pub fn new(limit: usize) -> Self {
        Self {
            done: VecDeque::new(),
            undone: Vec::new(),
            limit,
        }
    }

    /// Records a new step. The steps that were undone can no longer be
    /// redone, and the oldest step goes once there are more than the limit.
    pub fn push(&mut self, step: T) {
        self.undone.clear();
        self.done.push_back(step);
        while self.done.len() > self.limit {
            self.done.pop_front();
        }
    }

    /// The step that Undo would take back.
    pub fn to_undo(&self) -> Option<&T> {
        self.done.back()
    }

    /// The step that Undo would take back, to add to it: a drag that goes
    /// on.
    pub fn last_mut(&mut self) -> Option<&mut T> {
        self.done.back_mut()
    }

    /// The step that Redo would make again.
    pub fn to_redo(&self) -> Option<&T> {
        self.undone.last()
    }

    /// Records that the step of [`History::to_undo`] was taken back.
    pub fn undone(&mut self) {
        if let Some(step) = self.done.pop_back() {
            self.undone.push(step);
        }
    }

    /// Records that the step of [`History::to_redo`] was made again.
    pub fn redone(&mut self) {
        if let Some(step) = self.undone.pop() {
            self.done.push_back(step);
        }
    }

    pub fn clear(&mut self) {
        self.done.clear();
        self.undone.clear();
    }

    pub fn view(&self) -> HistoryView {
        HistoryView {
            undo: self.done.len(),
            redo: self.undone.len(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_and_redo_step_back_and_forth() {
        let mut history = History::default();
        assert_eq!(history.to_undo(), None);
        history.push(1);
        history.push(2);
        assert_eq!(history.view(), HistoryView { undo: 2, redo: 0 });
        assert_eq!(history.to_undo(), Some(&2));
        history.undone();
        assert_eq!(history.to_undo(), Some(&1));
        assert_eq!(history.to_redo(), Some(&2));
        history.undone();
        assert_eq!(history.view(), HistoryView { undo: 0, redo: 2 });
        assert_eq!(history.to_redo(), Some(&1));
        history.redone();
        assert_eq!(history.to_redo(), Some(&2));
        assert_eq!(history.to_undo(), Some(&1));
    }

    #[test]
    fn a_new_step_ends_what_could_be_redone() {
        let mut history = History::default();
        history.push(1);
        history.push(2);
        history.undone();
        history.push(3);
        assert_eq!(history.to_redo(), None);
        assert_eq!(history.view(), HistoryView { undo: 2, redo: 0 });
        assert_eq!(history.to_undo(), Some(&3));
    }

    #[test]
    fn keeps_the_last_50_steps() {
        let mut history = History::default();
        for step in 1..=51 {
            history.push(step);
        }
        assert_eq!(history.view().undo, LIMIT);
        for _ in 0..LIMIT {
            history.undone();
        }
        assert_eq!(history.to_undo(), None);
        assert_eq!(history.to_redo(), Some(&2), "step 1 is gone");
        for _ in 0..LIMIT {
            history.redone();
        }
        assert_eq!(history.to_undo(), Some(&51));
    }

    #[test]
    fn the_last_step_can_be_added_to() {
        let mut history = History::default();
        assert_eq!(history.last_mut(), None);
        history.push(1);
        history.push(2);
        if let Some(last) = history.last_mut() {
            *last = 20;
        }
        assert_eq!(history.to_undo(), Some(&20));
        assert_eq!(history.view(), HistoryView { undo: 2, redo: 0 });
    }

    #[test]
    fn recording_without_a_step_changes_nothing() {
        let mut history: History<u8> = History::default();
        history.undone();
        history.redone();
        assert_eq!(history.view(), HistoryView::default());
    }

    #[test]
    fn clearing_empties_both_ways() {
        let mut history = History::default();
        history.push(1);
        history.push(2);
        history.undone();
        history.clear();
        assert_eq!(history.view(), HistoryView::default());
    }
}
