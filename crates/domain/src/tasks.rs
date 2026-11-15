//! Projects and Tasks: Projects in the order of priority the user gives them, Tasks in one global rank, each in at most one
//! Project.

use chrono::NaiveDate;

use crate::model::{ProjectId, TaskId};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Project {
    pub id: ProjectId,
    pub title: String,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    pub id: TaskId,
    pub project: Option<ProjectId>,
    pub title: String,
    pub description: String,
    /// A done Task keeps its place in the global rank.
    pub done: bool,
    /// A day, no time.
    pub due: Option<NaiveDate>,
}

/// `order` with `id` moved to `position`, 0 first; a position past the end moves it last. None when `id` is not in
/// `order`.
pub fn moved<T: Copy + PartialEq>(order: &[T], id: T, position: usize) -> Option<Vec<T>> {
    let from = order.iter().position(|each| *each == id)?;
    let mut moved = order.to_vec();
    moved.remove(from);
    moved.insert(position.min(moved.len()), id);
    Some(moved)
}
