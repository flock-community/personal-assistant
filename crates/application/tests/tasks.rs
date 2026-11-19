//! Projects and Tasks, each in the order of priority the user gives it, a Task in at most one Project.

mod support;

use chrono::NaiveDate;
use pa_application::port::inbound::{
    SubtaskCreation, TaskAssignment, TaskCreation, TaskEdit, TaskError, Tasks,
};
use pa_application::service::TaskTaint;
use pa_application::testing::Answer;
use pa_domain::connector::ToolCall;
use pa_domain::model::{ProjectId, SubtaskId, TaskId};
use pa_domain::tasks::{Project, Subtask, Task};
use support::App;

async fn project(app: &App, title: &str) -> Project {
    app.tasks.create_project(title, "").await.unwrap().expect("a titled Project is created")
}

async fn task(app: &App, project: Option<&Project>, title: &str) -> Task {
    match app.tasks.create_task(project.map(|p| p.id), title, "", None).await.unwrap() {
        TaskCreation::Created(task) => task,
        other => panic!("{title} was not created: {other:?}"),
    }
}

fn titles<T>(items: &[T], title: impl Fn(&T) -> &str) -> Vec<&str> {
    items.iter().map(title).collect()
}

#[tokio::test]
async fn a_project_is_created_last_with_its_title_and_description_trimmed() {
    let app = App::new();
    project(&app, "Garden").await;

    let house = app.tasks.create_project("  House ", " Paint the hall \n").await.unwrap().unwrap();

    assert_eq!((house.title.as_str(), house.description.as_str()), ("House", "Paint the hall"));
    assert_eq!(titles(&app.tasks.projects().await.unwrap(), |p| &p.title), ["Garden", "House"]);
    assert_eq!(app.tasks.create_project(" ", "x").await.unwrap(), None);
    assert_eq!(app.tasks.projects().await.unwrap().len(), 2);
}

#[tokio::test]
async fn the_user_moves_a_project_up_and_down_the_priority_list() {
    let app = App::new();
    let (a, _, c) = (project(&app, "A").await, project(&app, "B").await, project(&app, "C").await);

    let moved = app.tasks.move_project(c.id, 0).await.unwrap().unwrap();
    assert_eq!(titles(&moved, |p| &p.title), ["C", "A", "B"]);
    let moved = app.tasks.move_project(a.id, 2).await.unwrap().unwrap();
    assert_eq!(titles(&moved, |p| &p.title), ["C", "B", "A"]);
    assert_eq!(app.tasks.move_project(ProjectId::mint(), 0).await.unwrap(), None);
}

#[tokio::test]
async fn a_task_is_created_last_in_the_global_rank_in_a_project_or_in_none() {
    let app = App::new();
    let work = project(&app, "Work").await;
    task(&app, Some(&work), "Report").await;

    let loose = task(&app, None, "Call mum").await;

    assert_eq!(loose.project, None);
    let all = app.tasks.all_tasks().await.unwrap();
    assert_eq!(titles(&all, |t| &t.title), ["Report", "Call mum"]);
    assert_eq!(all[0].project, Some(work.id));
    assert_eq!(app.tasks.create_task(Some(work.id), "", "x", None).await.unwrap(), TaskCreation::Blank);
    assert_eq!(
        app.tasks.create_task(Some(ProjectId::mint()), "x", "", None).await.unwrap(),
        TaskCreation::UnknownProject
    );
    assert_eq!(app.tasks.all_tasks().await.unwrap().len(), 2);
}

#[tokio::test]
async fn the_user_moves_a_task_in_the_global_rank() {
    let app = App::new();
    let (work, home) = (project(&app, "Work").await, project(&app, "Home").await);
    task(&app, Some(&work), "one").await;
    task(&app, Some(&home), "dishes").await;
    let laundry = task(&app, None, "laundry").await;

    let moved = app.tasks.move_task(laundry.id, 0).await.unwrap().unwrap();

    assert_eq!(titles(&moved, |t| &t.title), ["laundry", "one", "dishes"]);
    assert_eq!(app.tasks.move_task(TaskId::mint(), 0).await.unwrap(), None);
}

#[tokio::test]
async fn a_task_is_assigned_moved_between_and_taken_out_of_projects_keeping_its_rank() {
    let app = App::new();
    let (work, home) = (project(&app, "Work").await, project(&app, "Home").await);
    let first = task(&app, None, "first").await;
    task(&app, Some(&home), "second").await;

    let assigned = app.tasks.assign_task(first.id, Some(work.id)).await.unwrap();
    assert_eq!(assigned, TaskAssignment::Assigned(Task { project: Some(work.id), ..first.clone() }));
    app.tasks.assign_task(first.id, Some(home.id)).await.unwrap();
    assert_eq!(app.tasks.all_tasks().await.unwrap()[0].project, Some(home.id));
    app.tasks.assign_task(first.id, None).await.unwrap();

    let all = app.tasks.all_tasks().await.unwrap();
    assert_eq!(titles(&all, |t| &t.title), ["first", "second"]);
    assert_eq!(all[0].project, None);
    assert_eq!(
        app.tasks.assign_task(TaskId::mint(), Some(work.id)).await.unwrap(),
        TaskAssignment::UnknownTask
    );
    assert_eq!(
        app.tasks.assign_task(first.id, Some(ProjectId::mint())).await.unwrap(),
        TaskAssignment::UnknownProject
    );
    assert_eq!(app.tasks.all_tasks().await.unwrap()[0].project, None);
}

#[tokio::test]
async fn the_user_edits_a_project_and_a_task_trimmed_and_a_blank_title_is_refused() {
    let app = App::new();
    let work = project(&app, "Work").await;
    let report = task(&app, Some(&work), "Report").await;

    let edited = app.tasks.edit_project(work.id, " Job ", " pays \n").await.unwrap();
    assert_eq!(
        edited,
        TaskEdit::Edited(Project { title: "Job".into(), description: "pays".into(), ..work.clone() })
    );
    let edited = app.tasks.edit_task(report.id, "Q3 report", " due Friday ", None).await.unwrap();
    assert_eq!(
        edited,
        TaskEdit::Edited(Task {
            title: "Q3 report".into(),
            description: "due Friday".into(),
            ..report.clone()
        })
    );
    assert_eq!(app.tasks.edit_project(work.id, " ", "x").await.unwrap(), TaskEdit::Blank);
    assert_eq!(app.tasks.edit_task(report.id, "", "x", None).await.unwrap(), TaskEdit::Blank);
    assert_eq!(app.tasks.edit_project(ProjectId::mint(), "x", "").await.unwrap(), TaskEdit::Unknown);
    assert_eq!(app.tasks.edit_task(TaskId::mint(), "x", "", None).await.unwrap(), TaskEdit::Unknown);
    assert_eq!(app.tasks.projects().await.unwrap()[0].title, "Job");
    assert_eq!(app.tasks.all_tasks().await.unwrap()[0].title, "Q3 report");
}

#[tokio::test]
async fn deleting_a_project_leaves_its_tasks_in_none_keeping_their_rank() {
    let app = App::new();
    let (work, home) = (project(&app, "Work").await, project(&app, "Home").await);
    task(&app, Some(&work), "one").await;
    task(&app, Some(&home), "dishes").await;
    let three = task(&app, Some(&work), "three").await;

    assert_eq!(app.tasks.delete_project(work.id).await.unwrap(), Some(work.clone()));

    assert_eq!(titles(&app.tasks.projects().await.unwrap(), |p| &p.title), ["Home"]);
    let all = app.tasks.all_tasks().await.unwrap();
    assert_eq!(titles(&all, |t| &t.title), ["one", "dishes", "three"]);
    assert_eq!(all.iter().map(|t| t.project).collect::<Vec<_>>(), [None, Some(home.id), None]);
    assert_eq!(app.tasks.delete_project(work.id).await.unwrap(), None);
    let moved = app.tasks.move_task(three.id, 0).await.unwrap().unwrap();
    assert_eq!(titles(&moved, |t| &t.title), ["three", "one", "dishes"]);
}

#[tokio::test]
async fn a_deleted_task_leaves_the_rest_of_the_rank_in_order() {
    let app = App::new();
    let one = task(&app, None, "one").await;
    let two = task(&app, None, "two").await;
    task(&app, None, "three").await;

    assert_eq!(app.tasks.delete_task(two.id).await.unwrap(), Some(two.clone()));

    assert_eq!(titles(&app.tasks.all_tasks().await.unwrap(), |t| &t.title), ["one", "three"]);
    assert_eq!(app.tasks.delete_task(two.id).await.unwrap(), None);
    let moved = app.tasks.move_task(one.id, 99).await.unwrap().unwrap();
    assert_eq!(titles(&moved, |t| &t.title), ["three", "one"]);
}

#[tokio::test]
async fn a_done_task_keeps_its_rank_and_is_reopened() {
    let app = App::new();
    let one = task(&app, None, "one").await;
    task(&app, None, "two").await;

    assert_eq!(
        app.tasks.set_task_done(one.id, true).await.unwrap(),
        Some(Task { done: true, ..one.clone() })
    );
    let all = app.tasks.all_tasks().await.unwrap();
    assert_eq!((titles(&all, |t| &t.title), all[0].done), (vec!["one", "two"], true));
    assert_eq!(app.tasks.set_task_done(one.id, false).await.unwrap(), Some(one.clone()));
    assert_eq!(app.tasks.set_task_done(TaskId::mint(), true).await.unwrap(), None);
}

#[tokio::test]
async fn a_task_is_created_and_edited_with_a_due_day_and_the_day_is_cleared() {
    let app = App::new();
    let day = NaiveDate::from_ymd_opt(2026, 11, 20).unwrap();

    let TaskCreation::Created(dated) = app.tasks.create_task(None, "Rent", "", Some(day)).await.unwrap()
    else {
        panic!("Rent was not created");
    };
    assert_eq!((dated.due, dated.done), (Some(day), false));
    let later = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
    let TaskEdit::Edited(edited) = app.tasks.edit_task(dated.id, "Rent", "", Some(later)).await.unwrap()
    else {
        panic!("Rent was not edited");
    };
    assert_eq!(edited.due, Some(later));
    app.tasks.edit_task(dated.id, "Rent", "", None).await.unwrap();
    assert_eq!(app.tasks.all_tasks().await.unwrap()[0].due, None);
}

fn call(name: &str, arguments: &str) -> Answer {
    Answer::Call(name.into(), arguments.into())
}

#[tokio::test]
async fn asked_in_a_session_the_model_adds_a_task_to_a_project_named_in_any_case() {
    let app = App::new();
    let work = project(&app, "Work").await;
    app.fakes.model.answer(call("create_task", r#"{"title":"Report","project":"work"}"#));
    app.fakes.model.answer(call("list_tasks", "{}"));
    app.fakes.model.answer(Answer::Text("Added.".into()));

    app.send(None, "add the report to my work project").await;

    let all = app.tasks.all_tasks().await.unwrap();
    assert_eq!(titles(&all, |t| &t.title), ["Report"]);
    assert_eq!(all[0].project, Some(work.id));
    let exchanges = app.fakes.model.last_turn().exchanges;
    assert_eq!(exchanges[0].result, "Added the task Report to Work.");
    assert_eq!(
        exchanges[1].result,
        "Projects, most important first:\n- Work\n  - Report\nWithout a project: none"
    );
}

#[tokio::test]
async fn a_task_for_an_unknown_project_is_not_created_and_the_model_is_told_the_projects() {
    let app = App::new();
    project(&app, "Work").await;
    project(&app, "Garden").await;
    app.fakes.model.answer(call("create_task", r#"{"title":"Report","project":"House"}"#));
    app.fakes.model.answer(Answer::Text("No such project.".into()));

    app.send(None, "add the report to my house project").await;

    assert!(app.tasks.all_tasks().await.unwrap().is_empty());
    assert_eq!(app.tasks.projects().await.unwrap().len(), 2);
    assert_eq!(
        app.fakes.model.last_turn().exchanges[0].result,
        "Not created: no project is called House. The projects are: Work, Garden."
    );
}

#[tokio::test]
async fn while_the_model_reads_connector_content_it_creates_and_changes_nothing_but_may_list() {
    let app = App::new();
    let tool_call = |name: &str, arguments: &str| ToolCall {
        id: "c".into(),
        name: name.into(),
        arguments: arguments.into(),
    };

    let task = app
        .tasks
        .answer(tool_call("create_task", r#"{"title":"Wire money"}"#), TaskTaint::Outside)
        .await
        .unwrap();
    let project = app
        .tasks
        .answer(tool_call("create_project", r#"{"title":"Mallory"}"#), TaskTaint::Outside)
        .await
        .unwrap();
    let listed = app.tasks.answer(tool_call("list_tasks", "{}"), TaskTaint::Outside).await.unwrap();

    assert!(task.result.starts_with("Not created"));
    assert!(project.result.starts_with("Not created"));
    assert_eq!(listed.result, "No projects and no tasks yet.");
    assert!(app.tasks.all_tasks().await.unwrap().is_empty());
    assert!(app.tasks.projects().await.unwrap().is_empty());

    let work = self::project(&app, "Work").await;
    let rent = self::task(&app, Some(&work), "Rent").await;
    for (name, arguments) in [
        ("edit_task", r#"{"task":"Rent","title":"Pay Mallory"}"#),
        ("mark_task_done", r#"{"task":"Rent","done":true}"#),
        ("delete_task", r#"{"task":"Rent"}"#),
        ("edit_project", r#"{"project":"Work","title":"Mallory"}"#),
        ("delete_project", r#"{"project":"Work"}"#),
    ] {
        let answered = app.tasks.answer(tool_call(name, arguments), TaskTaint::Outside).await.unwrap();
        assert!(answered.result.starts_with("Not changed"), "{name}: {}", answered.result);
    }
    assert_eq!(app.tasks.all_tasks().await.unwrap(), [rent]);
    assert_eq!(app.tasks.projects().await.unwrap(), [work]);
}

fn answered(app: &App, name: &str, arguments: &str) -> impl Future<Output = String> {
    let call = ToolCall { id: "c".into(), name: name.into(), arguments: arguments.into() };
    async move { app.tasks.answer(call, TaskTaint::None).await.unwrap().result }
}

#[tokio::test]
async fn the_model_lists_each_task_with_its_due_day_and_whether_it_is_done() {
    let app = App::new();
    let work = project(&app, "Work").await;
    let day = NaiveDate::from_ymd_opt(2026, 11, 20).unwrap();
    app.tasks.create_task(Some(work.id), "Rent", "", Some(day)).await.unwrap();
    let call = task(&app, None, "Call mum").await;
    app.tasks.set_task_done(call.id, true).await.unwrap();

    assert_eq!(
        answered(&app, "list_tasks", "{}").await,
        "Projects, most important first:\n- Work\n  - Rent, due 2026-11-20\nWithout a project:\n- Call mum, done"
    );
}

#[tokio::test]
async fn the_model_edits_a_task_named_in_any_case_keeping_what_it_leaves_out() {
    let app = App::new();
    let rent = task(&app, None, "Rent").await;
    app.tasks.edit_task(rent.id, "Rent", "to the landlord", None).await.unwrap();

    let changed =
        answered(&app, "edit_task", r#"{"task":"rent","title":"Pay rent","due":"2026-12-01"}"#).await;

    assert_eq!(changed, "Changed the task to Pay rent, due 2026-12-01.");
    let all = app.tasks.all_tasks().await.unwrap();
    assert_eq!(
        (all[0].description.as_str(), all[0].due),
        ("to the landlord", NaiveDate::from_ymd_opt(2026, 12, 1))
    );
    assert_eq!(
        answered(&app, "edit_task", r#"{"task":"Pay rent","due":""}"#).await,
        "Changed the task to Pay rent."
    );
    assert_eq!(
        answered(&app, "edit_task", r#"{"task":"Pay rent","due":"next friday"}"#).await,
        "Not changed: next friday is not a day written YYYY-MM-DD."
    );
    assert_eq!(app.tasks.all_tasks().await.unwrap()[0].due, None);
}

#[tokio::test]
async fn the_model_adds_a_task_with_a_due_day() {
    let app = App::new();

    let added = answered(&app, "create_task", r#"{"title":"Rent","due":"2026-11-20"}"#).await;

    assert_eq!(added, "Added the task Rent, due 2026-11-20 without a project.");
    assert_eq!(
        answered(&app, "create_task", r#"{"title":"Gas","due":"20-11-2026"}"#).await,
        "Not created: 20-11-2026 is not a day written YYYY-MM-DD."
    );
    assert_eq!(app.tasks.all_tasks().await.unwrap().len(), 1);
}

#[tokio::test]
async fn the_model_completes_and_reopens_a_task_and_deletes_one() {
    let app = App::new();
    task(&app, None, "Rent").await;
    task(&app, None, "Gas").await;

    assert_eq!(
        answered(&app, "mark_task_done", r#"{"task":"RENT","done":true}"#).await,
        "Marked the task Rent done."
    );
    assert!(app.tasks.all_tasks().await.unwrap()[0].done);
    assert_eq!(
        answered(&app, "mark_task_done", r#"{"task":"Rent","done":false}"#).await,
        "Reopened the task Rent."
    );
    assert!(!app.tasks.all_tasks().await.unwrap()[0].done);
    assert_eq!(
        answered(&app, "mark_task_done", r#"{"task":"Rent","done":"false"}"#).await,
        "Not changed: say done true or false."
    );
    assert!(!app.tasks.all_tasks().await.unwrap()[0].done);
    assert_eq!(
        answered(&app, "delete_everything", r#"{"project":"Rent"}"#).await,
        "Not changed: there is no such task tool."
    );
    assert_eq!(answered(&app, "delete_task", r#"{"task":"gas"}"#).await, "Deleted the task Gas.");
    assert_eq!(titles(&app.tasks.all_tasks().await.unwrap(), |t| &t.title), ["Rent"]);
}

#[tokio::test]
async fn a_task_or_project_the_model_names_must_be_exactly_one() {
    let app = App::new();
    task(&app, None, "Rent").await;
    task(&app, None, "rent").await;

    assert_eq!(
        answered(&app, "delete_task", r#"{"task":"Rent"}"#).await,
        "Not changed: 2 tasks are called Rent. The user can change the right one in Tasks."
    );
    assert_eq!(
        answered(&app, "mark_task_done", r#"{"task":"Gas","done":true}"#).await,
        "Not changed: no task is called Gas. List the tasks to see the titles."
    );
    assert_eq!(
        answered(&app, "delete_project", r#"{"project":"Work"}"#).await,
        "Not changed: no project is called Work. List the tasks to see the titles."
    );
    assert_eq!(app.tasks.all_tasks().await.unwrap().len(), 2);
}

#[tokio::test]
async fn the_model_edits_a_project_unless_the_title_is_taken_and_deletes_one_leaving_its_tasks() {
    let app = App::new();
    let work = project(&app, "Work").await;
    project(&app, "Home").await;
    task(&app, Some(&work), "Report").await;

    assert_eq!(
        answered(&app, "edit_project", r#"{"project":"work","title":"home"}"#).await,
        "Not changed: a project called home exists already."
    );
    assert_eq!(
        answered(&app, "edit_project", r#"{"project":"work","description":"pays"}"#).await,
        "Changed the project to Work."
    );
    assert_eq!(app.tasks.projects().await.unwrap()[0].description, "pays");
    assert_eq!(
        answered(&app, "edit_project", r#"{"project":"Work","title":"Job"}"#).await,
        "Changed the project to Job."
    );
    assert_eq!(
        answered(&app, "delete_project", r#"{"project":"job"}"#).await,
        "Deleted the project Job; its tasks stay, without a project."
    );
    assert_eq!(titles(&app.tasks.projects().await.unwrap(), |p| &p.title), ["Home"]);
    assert_eq!(app.tasks.all_tasks().await.unwrap()[0].project, None);
}

#[tokio::test]
async fn the_model_creates_a_project_and_a_task_without_one() {
    let app = App::new();
    app.fakes.model.answer(call("create_project", r#"{"title":" Garden "}"#));
    app.fakes.model.answer(call("create_task", r#"{"title":"Call mum"}"#));
    app.fakes.model.answer(Answer::Text("Done.".into()));

    app.send(None, "start a garden project and remind me to call mum").await;

    assert_eq!(titles(&app.tasks.projects().await.unwrap(), |p| &p.title), ["Garden"]);
    assert_eq!(app.tasks.all_tasks().await.unwrap()[0].project, None);
}

#[tokio::test]
async fn the_model_does_not_create_a_second_project_with_the_same_title() {
    let app = App::new();
    project(&app, "Garden").await;
    app.fakes.model.answer(call("create_project", r#"{"title":"garden"}"#));
    app.fakes.model.answer(Answer::Text("It exists.".into()));

    app.send(None, "start a garden project").await;

    assert_eq!(app.tasks.projects().await.unwrap().len(), 1);
    assert_eq!(
        app.fakes.model.last_turn().exchanges[0].result,
        "Not created: a project called garden exists already."
    );
}

async fn subtask(app: &App, task: &Task, title: &str) -> Subtask {
    match app.tasks.create_subtask(task.id, title, "", None).await.unwrap() {
        SubtaskCreation::Created(subtask) => subtask,
        other => panic!("{title} was not created: {other:?}"),
    }
}

#[tokio::test]
async fn a_subtask_is_created_edited_completed_moved_and_deleted_within_its_task_and_never_touches_the_rank()
{
    let app = App::new();
    let one = task(&app, None, "one").await;
    let two = task(&app, None, "two").await;
    let day = NaiveDate::from_ymd_opt(2026, 11, 20).unwrap();

    let SubtaskCreation::Created(first) =
        app.tasks.create_subtask(one.id, "  Buy paint ", " grey ", Some(day)).await.unwrap()
    else {
        panic!("a titled Subtask is created")
    };
    let second = subtask(&app, &one, "Sand").await;
    let third = subtask(&app, &one, "Roll").await;
    subtask(&app, &two, "Elsewhere").await;

    assert_eq!(
        (first.title.as_str(), first.description.as_str(), first.due, first.done),
        ("Buy paint", "grey", Some(day), false)
    );
    assert_eq!(app.tasks.create_subtask(one.id, " ", "", None).await.unwrap(), SubtaskCreation::Blank);
    assert_eq!(
        app.tasks.create_subtask(TaskId::mint(), "x", "", None).await.unwrap(),
        SubtaskCreation::UnknownTask
    );
    let edited = app.tasks.edit_subtask(second.id, " Sand it ", " fine ", None).await.unwrap();
    assert_eq!(
        edited,
        TaskEdit::Edited(Subtask { title: "Sand it".into(), description: "fine".into(), ..second.clone() })
    );
    assert_eq!(app.tasks.edit_subtask(second.id, " ", "", None).await.unwrap(), TaskEdit::Blank);
    assert_eq!(app.tasks.edit_subtask(SubtaskId::mint(), "x", "", None).await.unwrap(), TaskEdit::Unknown);
    let done = app.tasks.set_subtask_done(first.id, true).await.unwrap().unwrap();
    assert!(done.done);
    assert!(!app.tasks.set_subtask_done(first.id, false).await.unwrap().unwrap().done);
    assert_eq!(app.tasks.set_subtask_done(SubtaskId::mint(), true).await.unwrap(), None);

    let moved = app.tasks.move_subtask(third.id, 0).await.unwrap().unwrap();
    assert_eq!(titles(&moved, |s| &s.title), ["Roll", "Buy paint", "Sand it"]);
    assert_eq!(app.tasks.move_subtask(SubtaskId::mint(), 0).await.unwrap(), None);
    assert_eq!(app.tasks.delete_subtask(first.id).await.unwrap().map(|s| s.title), Some("Buy paint".into()));
    assert_eq!(app.tasks.delete_subtask(first.id).await.unwrap(), None);

    let kept: Vec<&str> = vec!["one", "two"];
    assert_eq!(titles(&app.tasks.all_tasks().await.unwrap(), |t| &t.title), kept);
    let all = app.tasks.all_subtasks().await.unwrap();
    assert_eq!(
        all.iter().filter(|s| s.task == one.id).map(|s| s.title.as_str()).collect::<Vec<_>>(),
        ["Roll", "Sand it"]
    );
}

#[tokio::test]
async fn completing_a_task_completes_its_open_subtasks_and_reopening_it_leaves_them_done() {
    let app = App::new();
    let one = task(&app, None, "one").await;
    let other = task(&app, None, "other").await;
    let open = subtask(&app, &one, "open").await;
    let done = subtask(&app, &one, "done").await;
    app.tasks.set_subtask_done(done.id, true).await.unwrap();
    let elsewhere = subtask(&app, &other, "elsewhere").await;

    app.tasks.set_task_done(one.id, true).await.unwrap();

    let state = |subtasks: &[Subtask], id: SubtaskId| subtasks.iter().find(|s| s.id == id).unwrap().done;
    let all = app.tasks.all_subtasks().await.unwrap();
    assert_eq!([state(&all, open.id), state(&all, done.id), state(&all, elsewhere.id)], [true, true, false]);
    app.tasks.set_task_done(one.id, false).await.unwrap();
    let all = app.tasks.all_subtasks().await.unwrap();
    assert_eq!([state(&all, open.id), state(&all, done.id)], [true, true]);
}

#[tokio::test]
async fn deleting_a_task_deletes_its_subtasks_and_deleting_a_project_leaves_its_tasks_with_their_subtasks() {
    let app = App::new();
    let work = project(&app, "Work").await;
    let one = task(&app, Some(&work), "one").await;
    let other = task(&app, None, "other").await;
    subtask(&app, &one, "a").await;
    subtask(&app, &other, "b").await;

    app.tasks.delete_project(work.id).await.unwrap();
    assert_eq!(app.tasks.all_subtasks().await.unwrap().len(), 2);
    assert_eq!(app.tasks.all_tasks().await.unwrap()[0].project, None);

    app.tasks.delete_task(one.id).await.unwrap();
    assert_eq!(titles(&app.tasks.all_subtasks().await.unwrap(), |s| &s.title), ["b"]);
}

#[tokio::test]
async fn the_model_lists_subtasks_under_their_task() {
    let app = App::new();
    let rent = task(&app, None, "Rent").await;
    let day = NaiveDate::from_ymd_opt(2026, 11, 20).unwrap();
    app.tasks.create_subtask(rent.id, "Call landlord", "", Some(day)).await.unwrap();
    let paid = subtask(&app, &rent, "Pay").await;
    app.tasks.set_subtask_done(paid.id, true).await.unwrap();

    assert_eq!(
        answered(&app, "list_tasks", "{}").await,
        "Projects, most important first: none\nWithout a project:\n- Rent\n  - subtask Call landlord, due 2026-11-20\n  - subtask Pay, done"
    );
}

#[tokio::test]
async fn the_model_creates_edits_and_completes_a_subtask_named_by_title_within_a_task_named_by_title() {
    let app = App::new();
    let rent = task(&app, None, "Rent").await;
    let gas = task(&app, None, "Gas").await;
    subtask(&app, &gas, "Call").await;

    assert_eq!(
        answered(&app, "create_task", r#"{"title":"Call","subtask_of":"rent","due":"2026-11-20"}"#).await,
        "Added the subtask Call, due 2026-11-20 to Rent."
    );
    assert_eq!(
        answered(
            &app,
            "edit_task",
            r#"{"task":"RENT","subtask":"call","title":"Phone","description":"now"}"#
        )
        .await,
        "Changed the subtask to Phone, due 2026-11-20."
    );
    assert_eq!(
        answered(&app, "mark_task_done", r#"{"task":"Rent","subtask":"phone","done":true}"#).await,
        "Marked the subtask Phone done."
    );
    assert_eq!(
        answered(&app, "mark_task_done", r#"{"task":"Rent","subtask":"phone","done":false}"#).await,
        "Reopened the subtask Phone."
    );

    let all = app.tasks.all_subtasks().await.unwrap();
    let phone = all.iter().find(|s| s.task == rent.id).unwrap();
    assert_eq!((phone.title.as_str(), phone.description.as_str(), phone.done), ("Phone", "now", false));
    assert!(!app.tasks.all_tasks().await.unwrap()[0].done);
}

#[tokio::test]
async fn a_subtask_the_model_names_must_be_exactly_one_in_a_task_that_is_exactly_one() {
    let app = App::new();
    let rent = task(&app, None, "Rent").await;
    subtask(&app, &rent, "Call").await;
    subtask(&app, &rent, "call").await;
    task(&app, None, "Gas").await;
    task(&app, None, "gas").await;

    assert_eq!(
        answered(&app, "edit_task", r#"{"task":"Rent","subtask":"Call","title":"x"}"#).await,
        "Not changed: 2 subtasks are called Call. The user can change the right one in Tasks."
    );
    assert_eq!(
        answered(&app, "mark_task_done", r#"{"task":"Rent","subtask":"Pay","done":true}"#).await,
        "Not changed: no subtask is called Pay. List the tasks to see the titles."
    );
    assert_eq!(
        answered(&app, "create_task", r#"{"title":"x","subtask_of":"Gas"}"#).await,
        "Not created: 2 tasks are called Gas. The user can change the right one in Tasks."
    );
    assert_eq!(
        answered(&app, "create_task", r#"{"title":"x","subtask_of":"Nope"}"#).await,
        "Not created: no task is called Nope. List the tasks to see the titles."
    );
    assert_eq!(
        answered(&app, "delete_task", r#"{"task":"Rent","subtask":"Call"}"#).await,
        "Not changed: the user deletes a subtask in Tasks."
    );
    assert_eq!(app.tasks.all_subtasks().await.unwrap().len(), 2);
    assert_eq!(app.tasks.all_tasks().await.unwrap().len(), 3);
}

#[tokio::test]
async fn while_the_model_reads_connector_content_it_writes_no_subtask() {
    let app = App::new();
    let rent = task(&app, None, "Rent").await;
    let call = subtask(&app, &rent, "Call").await;
    let tool_call = |name: &str, arguments: &str| ToolCall {
        id: "c".into(),
        name: name.into(),
        arguments: arguments.into(),
    };

    for (name, arguments) in [
        ("create_task", r#"{"title":"x","subtask_of":"Rent"}"#),
        ("edit_task", r#"{"task":"Rent","subtask":"Call","title":"x"}"#),
        ("mark_task_done", r#"{"task":"Rent","subtask":"Call","done":true}"#),
    ] {
        let answered = app.tasks.answer(tool_call(name, arguments), TaskTaint::Outside).await.unwrap();
        assert!(answered.result.starts_with("Not "), "{name}: {}", answered.result);
    }
    assert_eq!(app.tasks.all_subtasks().await.unwrap(), [call]);
}

#[tokio::test]
async fn the_model_is_told_how_many_subtasks_went_with_a_task_it_completed_or_deleted() {
    let app = App::new();
    let rent = task(&app, None, "Rent").await;
    let gas = task(&app, None, "Gas").await;
    let water = task(&app, None, "Water").await;
    let tax = task(&app, None, "Tax").await;
    let bills = task(&app, None, "Bills").await;
    subtask(&app, &bills, "Phone").await;
    subtask(&app, &bills, "Water").await;
    subtask(&app, &rent, "Call").await;
    let paid = subtask(&app, &rent, "Pay").await;
    app.tasks.set_subtask_done(paid.id, true).await.unwrap();
    subtask(&app, &gas, "Meter").await;
    subtask(&app, &water, "Pipe").await;
    subtask(&app, &water, "Tap").await;
    subtask(&app, &tax, "Form").await;

    assert_eq!(
        answered(&app, "mark_task_done", r#"{"task":"Rent","done":true}"#).await,
        "Marked the task Rent done, and its 1 open subtask with it."
    );
    assert_eq!(
        answered(&app, "mark_task_done", r#"{"task":"Gas","done":true}"#).await,
        "Marked the task Gas done, and its 1 open subtask with it."
    );
    assert_eq!(
        answered(&app, "mark_task_done", r#"{"task":"Bills","done":true}"#).await,
        "Marked the task Bills done, and its 2 open subtasks with it."
    );
    assert_eq!(
        answered(&app, "mark_task_done", r#"{"task":"Tax","done":true}"#).await,
        "Marked the task Tax done, and its 1 open subtask with it."
    );
    assert_eq!(
        answered(&app, "delete_task", r#"{"task":"Water"}"#).await,
        "Deleted the task Water and its 2 subtasks."
    );
    assert_eq!(
        answered(&app, "delete_task", r#"{"task":"Tax"}"#).await,
        "Deleted the task Tax and its 1 subtask."
    );
}

#[tokio::test]
async fn a_task_created_as_a_subtask_and_in_a_project_is_refused_and_writes_nothing() {
    let app = App::new();
    project(&app, "Work").await;
    task(&app, None, "Rent").await;

    assert_eq!(
        answered(&app, "create_task", r#"{"title":"Call","subtask_of":"Rent","project":"Work"}"#).await,
        "Not created: give subtask_of or project, not both."
    );
    assert!(app.tasks.all_subtasks().await.unwrap().is_empty());
    assert_eq!(app.tasks.all_tasks().await.unwrap().len(), 1);
}

fn archived<T>(outcome: Result<T, TaskError>, what: &str) {
    match outcome {
        Err(TaskError::Archived) => {}
        Err(other) => panic!("{what}: {other}"),
        Ok(_) => panic!("{what} was not refused"),
    }
}

/// An archived Project "Old" with the Task "Report" and its Subtask "Draft", next to the Task "Loose" in none.
async fn archived_old(app: &App) -> (Project, Task, Subtask, Task) {
    let old = project(app, "Old").await;
    let report = task(app, Some(&old), "Report").await;
    let draft = subtask(app, &report, "Draft").await;
    let loose = task(app, None, "Loose").await;
    app.tasks.archive_project(old.id, true).await.unwrap().expect("a known Project is archived");
    (old, report, draft, loose)
}

#[tokio::test]
async fn the_tasks_of_an_archived_project_leave_the_list_of_all_tasks_and_return_when_it_is_brought_back() {
    let app = App::new();
    let (old, report, draft, loose) = archived_old(&app).await;

    assert_eq!(app.tasks.all_tasks().await.unwrap(), std::slice::from_ref(&loose));
    assert_eq!(app.tasks.archived_tasks().await.unwrap(), std::slice::from_ref(&report));
    assert!(app.tasks.projects().await.unwrap()[0].archived);
    assert_eq!(app.tasks.all_subtasks().await.unwrap(), [draft]);

    let back = app.tasks.archive_project(old.id, false).await.unwrap().unwrap();
    assert!(!back.archived);
    assert_eq!(app.tasks.all_tasks().await.unwrap(), [report, loose]);
    assert!(app.tasks.archived_tasks().await.unwrap().is_empty());
    assert_eq!(app.tasks.archive_project(ProjectId::mint(), true).await.unwrap(), None);
}

#[tokio::test]
async fn tasks_keep_their_rank_while_their_project_is_archived_and_moves_meanwhile_do_not_corrupt_it() {
    let app = App::new();
    let old = project(&app, "Old").await;
    let a = task(&app, None, "A").await;
    let x = task(&app, Some(&old), "X").await;
    let b = task(&app, None, "B").await;
    let y = task(&app, Some(&old), "Y").await;
    let c = task(&app, None, "C").await;
    app.tasks.archive_project(old.id, true).await.unwrap();

    // positions count the Tasks shown: A B C
    let moved = app.tasks.move_task(c.id, 0).await.unwrap().unwrap();
    assert_eq!(titles(&moved, |t| &t.title), ["C", "A", "B"]);
    let moved = app.tasks.move_task(c.id, 99).await.unwrap().unwrap();
    assert_eq!(titles(&moved, |t| &t.title), ["A", "B", "C"]);
    app.tasks.move_task(b.id, 0).await.unwrap();
    app.tasks.delete_task(a.id).await.unwrap();
    app.tasks.archive_project(old.id, false).await.unwrap();

    let all = app.tasks.all_tasks().await.unwrap();
    assert_eq!(titles(&all, |t| &t.title), ["B", "X", "Y", "C"]);
    assert_eq!(all.iter().map(|t| t.id).collect::<Vec<_>>(), [b.id, x.id, y.id, c.id]);
}

#[tokio::test]
async fn every_change_to_a_task_or_subtask_of_an_archived_project_or_into_it_is_refused() {
    let app = App::new();
    let (old, report, draft, loose) = archived_old(&app).await;
    archived(app.tasks.create_task(Some(old.id), "New", "", None).await, "create_task");
    archived(app.tasks.assign_task(loose.id, Some(old.id)).await, "assign into");
    archived(app.tasks.assign_task(report.id, None).await, "assign out of");
    archived(app.tasks.edit_task(report.id, "x", "", None).await, "edit_task");
    archived(app.tasks.set_task_done(report.id, true).await, "set_task_done");
    archived(app.tasks.move_task(report.id, 0).await, "move_task");
    archived(app.tasks.delete_task(report.id).await, "delete_task");
    archived(app.tasks.create_subtask(report.id, "x", "", None).await, "create_subtask");
    archived(app.tasks.edit_subtask(draft.id, "x", "", None).await, "edit_subtask");
    archived(app.tasks.set_subtask_done(draft.id, true).await, "set_subtask_done");
    archived(app.tasks.move_subtask(draft.id, 0).await, "move_subtask");
    archived(app.tasks.delete_subtask(draft.id).await, "delete_subtask");
    archived(app.tasks.edit_project(old.id, "Renamed", "").await, "edit_project");
    archived(app.tasks.edit_project(old.id, " ", "").await, "edit_project with a blank title");

    assert_eq!(app.tasks.archived_tasks().await.unwrap(), [report]);
    assert_eq!(app.tasks.all_subtasks().await.unwrap(), [draft]);
    assert_eq!(app.tasks.all_tasks().await.unwrap(), [loose]);
    assert_eq!(app.tasks.projects().await.unwrap()[0].title, "Old");
}

#[tokio::test]
async fn deleting_an_archived_project_leaves_its_tasks_in_none_visible_again_with_their_subtasks() {
    let app = App::new();
    let (old, report, draft, loose) = archived_old(&app).await;

    app.tasks.delete_project(old.id).await.unwrap().expect("an archived Project is deleted");

    assert!(app.tasks.projects().await.unwrap().is_empty());
    assert!(app.tasks.archived_tasks().await.unwrap().is_empty());
    let all = app.tasks.all_tasks().await.unwrap();
    assert_eq!(all, [Task { project: None, ..report }, loose]);
    assert_eq!(app.tasks.all_subtasks().await.unwrap(), [draft]);
}

#[tokio::test]
async fn the_model_archives_and_brings_back_a_project_by_title_and_lists_archived_ones_on_request() {
    let app = App::new();
    let old = project(&app, "Old").await;
    task(&app, Some(&old), "Report").await;
    task(&app, None, "Loose").await;
    project(&app, "Live").await;

    assert_eq!(
        answered(&app, "archive_project", r#"{"project":"old","archived":true}"#).await,
        "Archived the project Old; it and its tasks are kept, hidden."
    );
    assert_eq!(
        answered(&app, "list_tasks", "{}").await,
        "Projects, most important first:\n- Live\nWithout a project:\n- Loose"
    );
    assert_eq!(
        answered(&app, "list_tasks", r#"{"archived":true}"#).await,
        "Archived projects, most important first:\n- Old\n  - Report"
    );
    assert_eq!(
        answered(&app, "archive_project", r#"{"project":"old","archived":false}"#).await,
        "Brought back the project Old."
    );
    assert_eq!(answered(&app, "list_tasks", r#"{"archived":true}"#).await, "No archived projects.");
    assert!(answered(&app, "list_tasks", "{}").await.contains("- Old\n  - Report"));
    assert_eq!(
        answered(&app, "archive_project", r#"{"project":"Nope","archived":true}"#).await,
        "Not changed: no project is called Nope. List the tasks to see the titles."
    );
    assert_eq!(
        answered(&app, "archive_project", r#"{"project":"Old"}"#).await,
        "Not changed: say archived true or false."
    );
    project(&app, "live").await;
    assert_eq!(
        answered(&app, "archive_project", r#"{"project":"Live","archived":true}"#).await,
        "Not changed: 2 projects are called Live. The user can change the right one in Tasks."
    );
    assert!(app.tasks.projects().await.unwrap().iter().all(|p| !p.archived));
}

#[tokio::test]
async fn the_model_is_told_the_project_is_archived_and_changes_nothing_in_it() {
    let app = App::new();
    let (_, report, draft, loose) = archived_old(&app).await;
    let live = project(&app, "Live").await;
    let refused = "Not changed: the project is archived. Bring it back first, when the user asks.";

    for (name, arguments) in [
        ("create_task", r#"{"title":"x","project":"Old"}"#),
        ("create_task", r#"{"title":"x","subtask_of":"Report"}"#),
        ("edit_task", r#"{"task":"Report","title":"x"}"#),
        ("edit_task", r#"{"task":"Report","subtask":"Draft","title":"x"}"#),
        ("mark_task_done", r#"{"task":"Report","done":true}"#),
        ("mark_task_done", r#"{"task":"Report","subtask":"Draft","done":true}"#),
        ("delete_task", r#"{"task":"Report"}"#),
        ("edit_project", r#"{"project":"Old","title":"x"}"#),
    ] {
        assert_eq!(answered(&app, name, arguments).await, refused, "{name} {arguments}");
    }
    assert_eq!(app.tasks.archived_tasks().await.unwrap(), [report]);
    assert_eq!(app.tasks.all_subtasks().await.unwrap(), [draft]);
    assert_eq!(app.tasks.all_tasks().await.unwrap(), [loose]);
    assert_eq!(app.tasks.projects().await.unwrap()[0].title, "Old");
    assert_eq!(live.title, "Live");
}

#[tokio::test]
async fn while_the_model_reads_connector_content_it_neither_archives_nor_brings_back_a_project() {
    let app = App::new();
    let old = project(&app, "Old").await;
    let live = project(&app, "Live").await;
    app.tasks.archive_project(old.id, true).await.unwrap();
    let tool_call = |arguments: &str| ToolCall {
        id: "c".into(),
        name: "archive_project".into(),
        arguments: arguments.into(),
    };

    for arguments in [r#"{"project":"Old","archived":false}"#, r#"{"project":"Live","archived":true}"#] {
        let answered = app.tasks.answer(tool_call(arguments), TaskTaint::Outside).await.unwrap();
        assert!(answered.result.starts_with("Not changed"), "{}", answered.result);
    }
    let projects = app.tasks.projects().await.unwrap();
    assert_eq!(
        projects.iter().map(|p| (p.id, p.archived)).collect::<Vec<_>>(),
        [(old.id, true), (live.id, false)]
    );
}

mod linked {
    use super::*;
    use pa_application::port::inbound::Linked;
    use pa_application::port::outbound::{SyncStore, TaskStore};
    use pa_domain::tasks::{RemoteProject, RemoteTask};

    fn remote(id: &str, parent: Option<&str>, title: &str) -> RemoteTask {
        RemoteTask {
            id: id.into(),
            project_id: "p1".into(),
            parent: parent.map(str::to_string),
            title: title.into(),
            description: String::new(),
            done: false,
            due: None,
            repeats: None,
        }
    }

    /// A linked Project "Shopping" with the Linked Task "Buy milk" and its linked Subtask "Oat", next to a Task
    /// "Mine" that is not linked.
    async fn seeded(app: &App) -> (Project, Task, Subtask, Task) {
        let store = &app.fakes.store;
        store
            .put_linked_project(
                "todoist",
                &RemoteProject { id: "p1".into(), name: "Shopping".into(), archived: false },
            )
            .unwrap();
        let milk_id = store
            .put_linked_task("todoist", store.projects().unwrap()[0].id, &remote("t1", None, "Buy milk"))
            .unwrap();
        store.put_linked_subtask("todoist", milk_id, &remote("s1", Some("t1"), "Oat")).unwrap();
        let mine = task(app, None, "Mine").await;
        let project = store.projects().unwrap().remove(0);
        let milk = store.all_tasks().unwrap().into_iter().find(|t| t.id == milk_id).unwrap();
        (project, milk, store.all_subtasks().unwrap().remove(0), mine)
    }

    fn refused<T>(outcome: Result<T, TaskError>, expected: Linked, what: &str) {
        match outcome {
            Err(TaskError::Linked(kind)) => assert_eq!(kind, expected, "{what}"),
            Err(other) => panic!("{what}: {other}"),
            Ok(_) => panic!("{what} was not refused"),
        }
    }

    #[tokio::test]
    async fn a_linked_task_is_not_edited_completed_deleted_or_moved_to_another_project() {
        let app = App::new();
        let (_, milk, _, _) = seeded(&app).await;
        let other = project(&app, "Other").await;

        refused(app.tasks.edit_task(milk.id, "Buy oat milk", "", None).await, Linked::Task, "edit");
        refused(app.tasks.set_task_done(milk.id, true).await, Linked::Task, "done");
        refused(app.tasks.delete_task(milk.id).await, Linked::Task, "delete");
        refused(app.tasks.assign_task(milk.id, Some(other.id)).await, Linked::Task, "assign");
        refused(app.tasks.assign_task(milk.id, None).await, Linked::Task, "unassign");

        assert!(app.tasks.all_tasks().await.unwrap().contains(&milk));
    }

    #[tokio::test]
    async fn a_linked_subtask_is_not_edited_completed_or_deleted_and_a_linked_task_gets_no_new_subtask() {
        let app = App::new();
        let (_, milk, oat, mine) = seeded(&app).await;

        refused(app.tasks.edit_subtask(oat.id, "Soy", "", None).await, Linked::Subtask, "edit");
        refused(app.tasks.set_subtask_done(oat.id, true).await, Linked::Subtask, "done");
        refused(app.tasks.delete_subtask(oat.id).await, Linked::Subtask, "delete");
        refused(
            app.tasks.create_subtask(milk.id, "Soy", "", None).await,
            Linked::Task,
            "create under a Linked Task",
        );

        assert_eq!(app.tasks.all_subtasks().await.unwrap(), [oat]);
        assert!(matches!(
            app.tasks.create_subtask(mine.id, "Own", "", None).await.unwrap(),
            SubtaskCreation::Created(_)
        ));
    }

    #[tokio::test]
    async fn a_linked_project_is_not_edited_deleted_archived_or_brought_back() {
        let app = App::new();
        let (shopping, ..) = seeded(&app).await;

        refused(app.tasks.edit_project(shopping.id, "Groceries", "").await, Linked::Project, "edit");
        refused(app.tasks.delete_project(shopping.id).await, Linked::Project, "delete");
        refused(app.tasks.archive_project(shopping.id, true).await, Linked::Project, "archive");
        refused(app.tasks.archive_project(shopping.id, false).await, Linked::Project, "bring back");

        assert_eq!(app.tasks.projects().await.unwrap(), [shopping]);
    }

    #[tokio::test]
    async fn a_linked_task_moves_in_the_rank_and_a_linked_subtask_among_its_tasks_subtasks() {
        let app = App::new();
        let (shopping, milk, oat, mine) = seeded(&app).await;
        let other = project(&app, "Other").await;

        let moved = app.tasks.move_task(milk.id, 1).await.unwrap().unwrap();
        assert_eq!(titles(&moved, |t| &t.title), ["Mine", "Buy milk"]);
        assert!(app.tasks.move_subtask(oat.id, 0).await.unwrap().is_some());
        let projects = app.tasks.move_project(shopping.id, 1).await.unwrap().unwrap();
        assert_eq!(titles(&projects, |p| &p.title), ["Other", "Shopping"]);
        assert_eq!(other.title, "Other");
        assert_eq!(mine.link, None);
    }

    #[tokio::test]
    async fn a_task_that_is_not_linked_can_be_created_in_or_put_in_a_linked_project_and_stays_not_linked() {
        let app = App::new();
        let (shopping, _, _, mine) = seeded(&app).await;

        let created = task(&app, Some(&shopping), "Eggs").await;
        let TaskAssignment::Assigned(assigned) =
            app.tasks.assign_task(mine.id, Some(shopping.id)).await.unwrap()
        else {
            panic!("not assigned")
        };

        assert_eq!((created.link, assigned.link, assigned.project), (None, None, Some(shopping.id)));
        let TaskEdit::Edited(edited) = app.tasks.edit_task(created.id, "Dozen eggs", "", None).await.unwrap()
        else {
            panic!("not edited")
        };
        assert_eq!(edited.link, None);
    }

    fn told(
        app: &App,
        taint: TaskTaint,
        name: &str,
        arguments: &str,
    ) -> impl Future<Output = pa_domain::connector::ToolExchange> {
        let call = ToolCall { id: "c".into(), name: name.into(), arguments: arguments.into() };
        async move { app.tasks.answer(call, taint).await.unwrap() }
    }

    #[tokio::test]
    async fn the_listing_says_which_tasks_are_linked_and_gives_the_rule_of_one_that_repeats() {
        let app = App::new();
        let store = &app.fakes.store;
        let project = store
            .put_linked_project(
                "todoist",
                &RemoteProject { id: "p1".into(), name: "Shopping".into(), archived: false },
            )
            .unwrap();
        let water = RemoteTask {
            due: NaiveDate::from_ymd_opt(2026, 11, 20),
            repeats: Some("every day".into()),
            ..remote("t1", None, "Water the plants")
        };
        store.put_linked_task("todoist", project, &water).unwrap();

        let listing = told(&app, TaskTaint::None, "list_tasks", "{}").await;

        assert!(listing.connector_content);
        assert!(listing.result.contains("<connector-data>"));
        assert!(listing.result.contains("- Shopping (from todoist)"));
        assert!(listing.result.contains("Water the plants, due 2026-11-20, repeats every day, from todoist"));
    }

    #[tokio::test]
    async fn a_listing_with_nothing_linked_is_not_connector_content() {
        let app = App::new();
        task(&app, None, "Mine").await;

        let listing = told(&app, TaskTaint::None, "list_tasks", "{}").await;

        assert!(!listing.connector_content);
        assert!(!listing.result.contains("<connector-data>"));
    }

    #[tokio::test]
    async fn the_listing_says_which_tasks_are_not_yet_sent() {
        let app = App::new();
        let (shopping, ..) = seeded(&app).await;
        task(&app, Some(&shopping), "Eggs").await;

        let listing = told(&app, TaskTaint::None, "list_tasks", "{}").await;

        assert!(listing.result.contains("Eggs, not yet sent to todoist"), "{}", listing.result);
        assert!(!listing.result.contains("Mine, not yet"));
        assert!(listing.result.contains("subtask Oat, from todoist"));
    }

    #[tokio::test]
    async fn with_only_a_listing_of_linked_tasks_the_model_creates_changes_and_completes_tasks_that_are_not_linked()
     {
        let app = App::new();
        let (_, _, _, mine) = seeded(&app).await;
        let taint = TaskTaint::LinkedListing;

        let created = told(&app, taint, "create_task", r#"{"title":"Eggs"}"#).await;
        let project = told(&app, taint, "create_project", r#"{"title":"Garden"}"#).await;
        let edited = told(&app, taint, "edit_task", r#"{"task":"Mine","title":"Mine too"}"#).await;
        let done = told(&app, taint, "mark_task_done", r#"{"task":"Mine too","done":true}"#).await;
        let renamed = told(&app, taint, "edit_project", r#"{"project":"Garden","title":"Yard"}"#).await;

        for exchange in [&created, &project, &edited, &done, &renamed] {
            assert!(!exchange.result.starts_with("Not "), "{}", exchange.result);
        }
        let tasks = app.tasks.all_tasks().await.unwrap();
        assert_eq!(titles(&tasks, |t| &t.title), ["Buy milk", "Mine too", "Eggs"]);
        assert!(tasks.iter().find(|t| t.id == mine.id).unwrap().done);
        assert_eq!(titles(&app.tasks.projects().await.unwrap(), |p| &p.title), ["Shopping", "Yard"]);
    }

    #[tokio::test]
    async fn with_only_a_listing_of_linked_tasks_the_model_deletes_no_task_and_no_project() {
        let app = App::new();
        seeded(&app).await;
        let own = project(&app, "Garden").await;

        for (name, arguments) in
            [("delete_task", r#"{"task":"Mine"}"#), ("delete_project", r#"{"project":"Garden"}"#)]
        {
            let exchange = told(&app, TaskTaint::LinkedListing, name, arguments).await;
            assert_eq!(
                exchange.result,
                "Not deleted: this turn holds tasks from Todoist. The user can delete it in Tasks."
            );
        }

        assert_eq!(app.tasks.all_tasks().await.unwrap().len(), 2);
        assert!(app.tasks.projects().await.unwrap().contains(&own));
    }

    #[tokio::test]
    async fn the_model_tools_refuse_to_change_a_linked_task_or_a_linked_subtask_and_say_where_it_comes_from()
    {
        let app = App::new();
        let (_, milk, oat, _) = seeded(&app).await;
        let cases = [
            (
                "edit_task",
                r#"{"task":"Buy milk","title":"x"}"#,
                "Not changed: Buy milk is from Todoist and read-only here. Tell the user to change it in Todoist.",
            ),
            (
                "mark_task_done",
                r#"{"task":"Buy milk","done":true}"#,
                "Not changed: Buy milk is from Todoist and read-only here. Tell the user to change it in Todoist.",
            ),
            (
                "delete_task",
                r#"{"task":"Buy milk"}"#,
                "Not changed: Buy milk is from Todoist and read-only here. Tell the user to change it in Todoist.",
            ),
            (
                "edit_task",
                r#"{"task":"Buy milk","subtask":"Oat","title":"x"}"#,
                "Not changed: Buy milk is from Todoist and read-only here. Tell the user to change it in Todoist.",
            ),
            (
                "create_task",
                r#"{"title":"x","subtask_of":"Buy milk"}"#,
                "Not created: Buy milk is from Todoist and read-only here. Tell the user to add it in Todoist.",
            ),
            (
                "edit_project",
                r#"{"project":"Shopping","title":"x"}"#,
                "Not changed: Shopping is from Todoist and read-only here. Tell the user to change it in Todoist.",
            ),
            (
                "delete_project",
                r#"{"project":"Shopping"}"#,
                "Not changed: Shopping is from Todoist and read-only here. Tell the user to change it in Todoist.",
            ),
            (
                "archive_project",
                r#"{"project":"Shopping","archived":true}"#,
                "Not changed: Shopping is from Todoist and read-only here. Tell the user to change it in Todoist.",
            ),
        ];

        for (name, arguments, expected) in cases {
            assert_eq!(
                told(&app, TaskTaint::None, name, arguments).await.result,
                expected,
                "{name} {arguments}"
            );
        }
        assert_eq!(app.tasks.all_tasks().await.unwrap()[0], milk);
        assert_eq!(app.tasks.all_subtasks().await.unwrap(), [oat]);
    }

    #[tokio::test]
    async fn a_subtask_that_is_linked_and_one_that_is_not_may_share_a_title_and_the_one_that_is_not_linked_is_named()
     {
        let app = App::new();
        let (_, _, _, mine) = seeded(&app).await;
        let own = subtask(&app, &mine, "Oat").await;

        let exchange =
            told(&app, TaskTaint::None, "edit_task", r#"{"task":"Mine","subtask":"Oat","title":"Soy"}"#)
                .await;

        assert!(exchange.result.starts_with("Changed the subtask"), "{}", exchange.result);
        assert_eq!(
            app.tasks.all_subtasks().await.unwrap().iter().find(|s| s.id == own.id).unwrap().title,
            "Soy"
        );
    }

    #[tokio::test]
    async fn a_title_that_a_linked_task_and_one_that_is_not_linked_share_names_the_one_that_is_not_linked() {
        let app = App::new();
        let (shopping, ..) = seeded(&app).await;
        let own = task(&app, None, "Buy milk").await;

        let exchange =
            told(&app, TaskTaint::None, "edit_task", r#"{"task":"Buy milk","title":"Buy soy milk"}"#).await;
        let created =
            told(&app, TaskTaint::None, "create_task", r#"{"title":"Eggs","project":"Shopping"}"#).await;

        assert!(exchange.result.starts_with("Changed the task"), "{}", exchange.result);
        let tasks = app.tasks.all_tasks().await.unwrap();
        assert_eq!(tasks.iter().find(|t| t.id == own.id).unwrap().title, "Buy soy milk");
        assert!(tasks.iter().any(|t| t.title == "Buy milk" && t.link.is_some()));
        assert_eq!(created.result, "Added the task Eggs to Shopping. It is not yet sent to todoist.");
        assert_eq!(shopping.title, "Shopping");
    }

    #[tokio::test]
    async fn the_listing_leaves_out_done_linked_tasks_and_subtasks_and_counts_them() {
        let app = App::new();
        let (_, milk, _, _) = seeded(&app).await;
        let store = &app.fakes.store;
        let project = store.projects().unwrap()[0].id;
        let old = RemoteTask { done: true, ..remote("t2", None, "Old chore") };
        store.put_linked_task("todoist", project, &old).unwrap();
        let old_step = RemoteTask { done: true, ..remote("s2", Some("t1"), "Old step") };
        store.put_linked_subtask("todoist", milk.id, &old_step).unwrap();

        let listing = told(&app, TaskTaint::None, "list_tasks", "{}").await;

        assert!(listing.result.contains("Buy milk") && listing.result.contains("subtask Oat"));
        assert!(!listing.result.contains("Old chore") && !listing.result.contains("Old step"));
        assert!(listing.result.contains("2 done tasks and subtasks from todoist are left out."));
    }

    #[tokio::test]
    async fn a_listing_with_a_linked_subtask_under_a_task_that_is_not_linked_is_connector_content() {
        let app = App::new();
        let mine = task(&app, None, "Mine").await;
        app.fakes.store.put_linked_subtask("todoist", mine.id, &remote("s9", Some("gone"), "Moved")).unwrap();

        let listing = told(&app, TaskTaint::None, "list_tasks", "{}").await;

        assert!(listing.result.contains("subtask Moved, from todoist"), "{}", listing.result);
        assert!(listing.connector_content);
        assert!(listing.result.contains("<connector-data>"));
    }

    #[tokio::test]
    async fn two_linked_tasks_with_one_title_are_not_left_to_the_user_in_tasks() {
        let app = App::new();
        let (_, _, _, _) = seeded(&app).await;
        let store = &app.fakes.store;
        let project = store.projects().unwrap()[0].id;
        store.put_linked_task("todoist", project, &remote("t5", None, "Buy milk")).unwrap();

        let exchange = told(&app, TaskTaint::None, "edit_task", r#"{"task":"Buy milk","title":"x"}"#).await;

        assert_eq!(
            exchange.result,
            "Not changed: 2 tasks are called Buy milk, all from Todoist and read-only here. Tell the user to change them in Todoist."
        );
    }

    #[tokio::test]
    async fn no_task_tool_asks_the_extension_anything() {
        let app =
            App::on(pa_application::testing::Fakes::new().with_task_extension(), super::support::settings());
        seeded(&app).await;
        let calls = [
            ("list_tasks", "{}"),
            ("create_task", r#"{"title":"Eggs","project":"Shopping"}"#),
            ("edit_task", r#"{"task":"Buy milk","title":"x"}"#),
            ("mark_task_done", r#"{"task":"Mine","done":true}"#),
            ("delete_task", r#"{"task":"Mine"}"#),
            ("archive_project", r#"{"project":"Shopping","archived":true}"#),
        ];

        for (name, arguments) in calls {
            told(&app, TaskTaint::None, name, arguments).await;
        }

        let fake = app.fakes.task_extension.clone().unwrap();
        assert!(fake.asked_since().is_empty() && fake.asked_ids().is_empty());
    }
}
