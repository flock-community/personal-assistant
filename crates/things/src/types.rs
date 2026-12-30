use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Open,
    Completed,
    Canceled,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectRef {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AreaRef {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToDo {
    pub id: String,
    pub title: String,
    pub notes: String,
    pub status: Status,
    pub activation_date: Option<NaiveDate>,
    pub due_date: Option<NaiveDate>,
    pub tags: Vec<String>,
    pub project: Option<ProjectRef>,
    pub area: Option<AreaRef>,
    pub creation_date: Option<NaiveDate>,
    pub modification_date: Option<NaiveDate>,
    pub completion_date: Option<NaiveDate>,
    #[serde(default)]
    pub trashed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub title: String,
    pub notes: String,
    pub status: Status,
    pub activation_date: Option<NaiveDate>,
    pub due_date: Option<NaiveDate>,
    pub tags: Vec<String>,
    pub area: Option<AreaRef>,
    pub creation_date: Option<NaiveDate>,
    pub modification_date: Option<NaiveDate>,
    pub completion_date: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Area {
    pub id: String,
    pub name: String,
    pub tags: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum List {
    Inbox,
    Today,
    Upcoming,
    Anytime,
    Someday,
    Logbook,
    Trash,
}

impl List {
    pub fn things_name(&self) -> &'static str {
        match self {
            List::Inbox => "Inbox",
            List::Today => "Today",
            List::Upcoming => "Upcoming",
            List::Anytime => "Anytime",
            List::Someday => "Someday",
            List::Logbook => "Logbook",
            List::Trash => "Trash",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub enum When {
    #[default]
    Anytime,
    Today,
    Tomorrow,
    Evening,
    Someday,
    Date(NaiveDate),
}

impl When {
    pub fn to_arg(&self) -> String {
        match self {
            When::Anytime => "anytime".into(),
            When::Today => "today".into(),
            When::Tomorrow => "tomorrow".into(),
            When::Evening => "evening".into(),
            When::Someday => "someday".into(),
            When::Date(d) => d.format("%Y-%m-%d").to_string(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct NewToDo {
    pub title: String,
    pub notes: Option<String>,
    pub when: Option<When>,
    pub deadline: Option<NaiveDate>,
    pub tags: Vec<String>,
    pub project_id: Option<String>,
    pub area_id: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct NewProject {
    pub title: String,
    pub notes: Option<String>,
    pub when: Option<When>,
    pub deadline: Option<NaiveDate>,
    pub tags: Vec<String>,
    pub area_id: Option<String>,
}

/// One-shot result of reading every open to-do and all projects, returned by `open_snapshot`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    pub projects: Vec<Project>,
    pub todos: Vec<ToDo>,
}

#[derive(Clone, Debug, Default)]
pub struct ToDoChange {
    pub title: Option<String>,
    pub notes: Option<String>,
    pub when: Option<When>,
    pub deadline: Option<Option<NaiveDate>>,
    pub tags: Option<Vec<String>>,
}

#[derive(Clone, Debug)]
pub enum TodosFilter {
    ProjectId(String),
    AreaId(String),
    Tag(String),
}

#[derive(Clone, Debug)]
pub enum MoveTarget {
    List(List),
    ProjectId(String),
}
