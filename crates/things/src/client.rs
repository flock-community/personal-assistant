use serde_json::json;

use crate::{
    Error, Runner,
    types::{Area, List, MoveTarget, NewProject, NewToDo, Project, Snapshot, ToDo, ToDoChange, TodosFilter},
};

pub(crate) const SCRIPT_LIST: &str =
    concat!(include_str!("../scripts/serialize.js"), include_str!("../scripts/list.js"));
pub(crate) const SCRIPT_TODOS: &str =
    concat!(include_str!("../scripts/serialize.js"), include_str!("../scripts/todos.js"));
pub(crate) const SCRIPT_PROJECTS: &str =
    concat!(include_str!("../scripts/serialize.js"), include_str!("../scripts/projects.js"));
pub(crate) const SCRIPT_AREAS: &str = include_str!("../scripts/areas.js");
pub(crate) const SCRIPT_TAGS: &str = include_str!("../scripts/tags.js");
pub(crate) const SCRIPT_TODO: &str =
    concat!(include_str!("../scripts/serialize.js"), include_str!("../scripts/todo.js"));
pub(crate) const SCRIPT_PROJECT: &str =
    concat!(include_str!("../scripts/serialize.js"), include_str!("../scripts/project.js"));
pub(crate) const SCRIPT_ADD_TODO: &str = concat!(
    include_str!("../scripts/serialize.js"),
    include_str!("../scripts/place.js"),
    include_str!("../scripts/add_todo.js")
);
pub(crate) const SCRIPT_ADD_PROJECT: &str = concat!(
    include_str!("../scripts/serialize.js"),
    include_str!("../scripts/place.js"),
    include_str!("../scripts/add_project.js")
);
pub(crate) const SCRIPT_UPDATE_TODO: &str = concat!(
    include_str!("../scripts/serialize.js"),
    include_str!("../scripts/place.js"),
    include_str!("../scripts/update_todo.js")
);
pub(crate) const SCRIPT_COMPLETE: &str = include_str!("../scripts/complete.js");
pub(crate) const SCRIPT_CANCEL: &str = include_str!("../scripts/cancel.js");
pub(crate) const SCRIPT_REOPEN: &str = include_str!("../scripts/reopen.js");
pub(crate) const SCRIPT_DELETE: &str = include_str!("../scripts/delete.js");
pub(crate) const SCRIPT_MOVE_TO: &str =
    concat!(include_str!("../scripts/place.js"), include_str!("../scripts/move_to.js"));
pub(crate) const SCRIPT_OPEN_SNAPSHOT: &str =
    concat!(include_str!("../scripts/serialize.js"), include_str!("../scripts/open_snapshot.js"));

pub struct Things<R: Runner> {
    #[cfg(test)]
    pub(crate) runner: R,
    #[cfg(not(test))]
    runner: R,
}

impl<R: Runner> Things<R> {
    pub fn new(runner: R) -> Self {
        Self { runner }
    }

    /// One osascript call that returns all projects (open and closed) and all open to-dos (project-based
    /// and project-less from Inbox and areas). Trash and Logbook are excluded.
    pub fn open_snapshot(&self) -> Result<Snapshot, Error> {
        let out = self.runner.run(SCRIPT_OPEN_SNAPSHOT, &[])?;
        serde_json::from_str(&out).map_err(|e| Error::Parse(e.to_string()))
    }

    pub fn list(&self, list: List) -> Result<Vec<ToDo>, Error> {
        let arg = json!({ "list": list.things_name() }).to_string();
        let out = self.runner.run(SCRIPT_LIST, &[arg])?;
        serde_json::from_str(&out).map_err(|e| Error::Parse(e.to_string()))
    }

    pub fn todos(&self, filter: TodosFilter) -> Result<Vec<ToDo>, Error> {
        let arg = match &filter {
            TodosFilter::ProjectId(id) => json!({ "project_id": id }),
            TodosFilter::AreaId(id) => json!({ "area_id": id }),
            TodosFilter::Tag(tag) => json!({ "tag": tag }),
        };
        let out = self.runner.run(SCRIPT_TODOS, &[arg.to_string()])?;
        serde_json::from_str(&out).map_err(|e| Error::Parse(e.to_string()))
    }

    pub fn projects(&self) -> Result<Vec<Project>, Error> {
        let out = self.runner.run(SCRIPT_PROJECTS, &[])?;
        serde_json::from_str(&out).map_err(|e| Error::Parse(e.to_string()))
    }

    pub fn areas(&self) -> Result<Vec<Area>, Error> {
        let out = self.runner.run(SCRIPT_AREAS, &[])?;
        serde_json::from_str(&out).map_err(|e| Error::Parse(e.to_string()))
    }

    pub fn tags(&self) -> Result<Vec<String>, Error> {
        let out = self.runner.run(SCRIPT_TAGS, &[])?;
        serde_json::from_str(&out).map_err(|e| Error::Parse(e.to_string()))
    }

    pub fn todo(&self, id: &str) -> Result<ToDo, Error> {
        let arg = json!({ "id": id }).to_string();
        let out = self.runner.run(SCRIPT_TODO, &[arg])?;
        serde_json::from_str(&out).map_err(|e| Error::Parse(e.to_string()))
    }

    pub fn project(&self, id: &str) -> Result<Project, Error> {
        let arg = json!({ "id": id }).to_string();
        let out = self.runner.run(SCRIPT_PROJECT, &[arg])?;
        serde_json::from_str(&out).map_err(|e| Error::Parse(e.to_string()))
    }

    pub fn add_todo(&self, new: NewToDo) -> Result<ToDo, Error> {
        let mut obj = serde_json::Map::new();
        obj.insert("title".into(), json!(new.title));
        if let Some(notes) = new.notes {
            obj.insert("notes".into(), json!(notes));
        }
        if let Some(when) = new.when {
            obj.insert("when".into(), json!(when.to_arg()));
        }
        if let Some(deadline) = new.deadline {
            obj.insert("deadline".into(), json!(deadline.format("%Y-%m-%d").to_string()));
        }
        if !new.tags.is_empty() {
            obj.insert("tags".into(), json!(new.tags));
        }
        if let Some(id) = new.project_id {
            obj.insert("project_id".into(), json!(id));
        }
        if let Some(id) = new.area_id {
            obj.insert("area_id".into(), json!(id));
        }
        let arg = serde_json::Value::Object(obj).to_string();
        let out = self.runner.run(SCRIPT_ADD_TODO, &[arg])?;
        serde_json::from_str(&out).map_err(|e| Error::Parse(e.to_string()))
    }

    pub fn add_project(&self, new: NewProject) -> Result<Project, Error> {
        let mut obj = serde_json::Map::new();
        obj.insert("title".into(), json!(new.title));
        if let Some(notes) = new.notes {
            obj.insert("notes".into(), json!(notes));
        }
        if let Some(when) = new.when {
            obj.insert("when".into(), json!(when.to_arg()));
        }
        if let Some(deadline) = new.deadline {
            obj.insert("deadline".into(), json!(deadline.format("%Y-%m-%d").to_string()));
        }
        if !new.tags.is_empty() {
            obj.insert("tags".into(), json!(new.tags));
        }
        if let Some(id) = new.area_id {
            obj.insert("area_id".into(), json!(id));
        }
        let arg = serde_json::Value::Object(obj).to_string();
        let out = self.runner.run(SCRIPT_ADD_PROJECT, &[arg])?;
        serde_json::from_str(&out).map_err(|e| Error::Parse(e.to_string()))
    }

    pub fn update_todo(&self, id: &str, change: ToDoChange) -> Result<ToDo, Error> {
        let mut obj = serde_json::Map::new();
        obj.insert("id".into(), json!(id));
        if let Some(title) = change.title {
            obj.insert("title".into(), json!(title));
        }
        if let Some(notes) = change.notes {
            obj.insert("notes".into(), json!(notes));
        }
        if let Some(when) = change.when {
            obj.insert("when".into(), json!(when.to_arg()));
        }
        if let Some(deadline) = change.deadline {
            match deadline {
                Some(d) => obj.insert("deadline".into(), json!(d.format("%Y-%m-%d").to_string())),
                None => obj.insert("deadline".into(), json!(null)),
            };
        }
        if let Some(tags) = change.tags {
            obj.insert("tags".into(), json!(tags));
        }
        let arg = serde_json::Value::Object(obj).to_string();
        let out = self.runner.run(SCRIPT_UPDATE_TODO, &[arg])?;
        serde_json::from_str(&out).map_err(|e| Error::Parse(e.to_string()))
    }

    pub fn complete(&self, id: &str) -> Result<(), Error> {
        let arg = json!({ "id": id }).to_string();
        self.runner.run(SCRIPT_COMPLETE, &[arg])?;
        Ok(())
    }

    pub fn cancel(&self, id: &str) -> Result<(), Error> {
        let arg = json!({ "id": id }).to_string();
        self.runner.run(SCRIPT_CANCEL, &[arg])?;
        Ok(())
    }

    pub fn reopen(&self, id: &str) -> Result<(), Error> {
        let arg = json!({ "id": id }).to_string();
        self.runner.run(SCRIPT_REOPEN, &[arg])?;
        Ok(())
    }

    pub fn delete(&self, id: &str) -> Result<(), Error> {
        let arg = json!({ "id": id }).to_string();
        self.runner.run(SCRIPT_DELETE, &[arg])?;
        Ok(())
    }

    pub fn move_to(&self, id: &str, target: MoveTarget) -> Result<(), Error> {
        let arg = match &target {
            MoveTarget::List(list) => json!({ "id": id, "list": list.things_name() }),
            MoveTarget::ProjectId(pid) => json!({ "id": id, "project_id": pid }),
        };
        self.runner.run(SCRIPT_MOVE_TO, &[arg.to_string()])?;
        Ok(())
    }
}
