//! The Task service over the real store: a user's write and the Sync's archive of a Project never interleave, so a
//! write cannot land on a Project archived after its check.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::NaiveDate;
use pa_adapters::outbound::persistence::SqliteStore;
use pa_application::port::inbound::{TaskAssignment, TaskEdit, Tasks};
use pa_application::port::outbound::{StoreError, TaskStore, Transactions};
use pa_application::service::{Ports, Syncs, TaskService};
use pa_application::testing::Fakes;
use pa_domain::model::{ProjectId, SubtaskId, TaskId};
use pa_domain::tasks::{Project, Subtask, Task};

/// Forwards what the check and the edit use. `before_edit` runs just before the edit reaches the store, which is
/// after the archived check and before the write.
struct Gate {
    inner: SqliteStore,
    before_edit: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

impl TaskStore for Gate {
    fn projects(&self) -> Result<Vec<Project>, StoreError> {
        self.inner.projects()
    }
    fn all_tasks(&self) -> Result<Vec<Task>, StoreError> {
        self.inner.all_tasks()
    }
    fn edit_task(
        &self,
        id: TaskId,
        title: &str,
        description: &str,
        due: Option<NaiveDate>,
    ) -> Result<Option<Task>, StoreError> {
        if let Some(hook) = self.before_edit.lock().unwrap().take() {
            hook();
        }
        self.inner.edit_task(id, title, description, due)
    }
    fn add_project(&self, _: &Project) -> Result<(), StoreError> {
        unimplemented!()
    }
    fn move_project(&self, _: ProjectId, _: usize) -> Result<bool, StoreError> {
        unimplemented!()
    }
    fn edit_project(&self, _: ProjectId, _: &str, _: &str) -> Result<Option<Project>, StoreError> {
        unimplemented!()
    }
    fn set_project_archived(&self, _: ProjectId, _: bool) -> Result<Option<Project>, StoreError> {
        unimplemented!()
    }
    fn delete_project(&self, _: ProjectId) -> Result<Option<Project>, StoreError> {
        unimplemented!()
    }
    fn add_task(&self, _: &Task) -> Result<bool, StoreError> {
        unimplemented!()
    }
    fn move_task(&self, _: TaskId, _: usize) -> Result<bool, StoreError> {
        unimplemented!()
    }
    fn assign_task(&self, _: TaskId, _: Option<ProjectId>) -> Result<TaskAssignment, StoreError> {
        unimplemented!()
    }
    fn set_task_done(&self, _: TaskId, _: bool) -> Result<Option<Task>, StoreError> {
        unimplemented!()
    }
    fn delete_task(&self, _: TaskId) -> Result<Option<Task>, StoreError> {
        unimplemented!()
    }
    fn all_subtasks(&self) -> Result<Vec<Subtask>, StoreError> {
        unimplemented!()
    }
    fn add_subtask(&self, _: &Subtask) -> Result<bool, StoreError> {
        unimplemented!()
    }
    fn move_subtask(&self, _: SubtaskId, _: usize) -> Result<Option<Vec<Subtask>>, StoreError> {
        unimplemented!()
    }
    fn edit_subtask(
        &self,
        _: SubtaskId,
        _: &str,
        _: &str,
        _: Option<NaiveDate>,
    ) -> Result<Option<Subtask>, StoreError> {
        unimplemented!()
    }
    fn set_subtask_done(&self, _: SubtaskId, _: bool) -> Result<Option<Subtask>, StoreError> {
        unimplemented!()
    }
    fn delete_subtask(&self, _: SubtaskId) -> Result<Option<Subtask>, StoreError> {
        unimplemented!()
    }
}

#[tokio::test]
async fn an_archive_from_the_background_waits_for_a_user_write_that_has_passed_its_archived_check() {
    let store = SqliteStore::open_in_memory().unwrap();
    let project = Project {
        id: ProjectId::mint(),
        title: "Work".into(),
        description: String::new(),
        archived: false,
        link: None,
    };
    store.add_project(&project).unwrap();
    let task = Task {
        id: TaskId::mint(),
        project: Some(project.id),
        title: "Report".into(),
        description: String::new(),
        done: false,
        due: None,
        link: None,
        repeats: None,
        unsent: None,
    };
    store.add_task(&task).unwrap();
    // The archive is what a Sync does: a transaction on another thread, started while the edit is between its check
    // and its write.
    let archiver = Arc::new(Mutex::new(None));
    let started = archiver.clone();
    let background = store.clone();
    let hook = move || {
        *started.lock().unwrap() = Some(std::thread::spawn(move || {
            background.run(&mut || background.set_project_archived(project.id, true).map(drop)).unwrap();
        }));
        std::thread::sleep(Duration::from_millis(200));
        let waiting = !started.lock().unwrap().as_ref().unwrap().is_finished();
        assert!(waiting, "the archive ran between the check and the write");
    };
    let gate = Arc::new(Gate { inner: store.clone(), before_edit: Mutex::new(Some(Box::new(hook))) });
    let ports = Ports { tasks: gate, transactions: Arc::new(store.clone()), ..Fakes::new().ports() };
    let service = TaskService::new(ports.clone(), Arc::new(Syncs::new(&ports)));

    let edited = service.edit_task(task.id, "Q3 report", "", None).await.unwrap();

    assert!(matches!(edited, TaskEdit::Edited(_)));
    archiver.lock().unwrap().take().unwrap().join().unwrap();
    assert!(store.projects().unwrap()[0].archived);
    assert_eq!(store.all_tasks().unwrap()[0].title, "Q3 report");
}
