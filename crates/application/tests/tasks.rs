//! Projects and Tasks, each in the order of priority the user gives it, a Task in at most one Project.

mod support;

use pa_application::port::inbound::{TaskAssignment, TaskCreation, Tasks};
use pa_domain::model::{ProjectId, TaskId};
use pa_domain::tasks::{Project, Task};
use support::App;

async fn project(app: &App, title: &str) -> Project {
    app.tasks.create_project(title, "").await.unwrap().expect("a titled Project is created")
}

async fn task(app: &App, project: Option<&Project>, title: &str) -> Task {
    match app.tasks.create_task(project.map(|p| p.id), title, "").await.unwrap() {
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
    assert_eq!(app.tasks.create_task(Some(work.id), "", "x").await.unwrap(), TaskCreation::Blank);
    assert_eq!(
        app.tasks.create_task(Some(ProjectId::mint()), "x", "").await.unwrap(),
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
