//! Projects and their Tasks, each in the order of priority the user gives it.

mod support;

use pa_application::port::inbound::{TaskCreation, Tasks};
use pa_domain::model::{ProjectId, TaskId};
use pa_domain::tasks::{Project, Task};
use support::App;

async fn project(app: &App, title: &str) -> Project {
    app.tasks.create_project(title, "").await.unwrap().expect("a titled Project is created")
}

async fn task(app: &App, project: &Project, title: &str) -> Task {
    match app.tasks.create_task(project.id, title, "").await.unwrap() {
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
async fn a_task_is_created_last_in_the_global_rank_and_listed_with_its_own_project() {
    let app = App::new();
    let (work, home) = (project(&app, "Work").await, project(&app, "Home").await);
    task(&app, &work, "Report").await;
    task(&app, &home, "Dishes").await;

    let review = task(&app, &work, "Review").await;

    assert_eq!(review.project, work.id);
    assert_eq!(titles(&app.tasks.all_tasks().await.unwrap(), |t| &t.title), ["Report", "Dishes", "Review"]);
    assert_eq!(titles(&app.tasks.tasks(work.id).await.unwrap().unwrap(), |t| &t.title), ["Report", "Review"]);
    assert_eq!(titles(&app.tasks.tasks(home.id).await.unwrap().unwrap(), |t| &t.title), ["Dishes"]);
    assert_eq!(app.tasks.create_task(work.id, "", "x").await.unwrap(), TaskCreation::Blank);
    assert_eq!(
        app.tasks.create_task(ProjectId::mint(), "x", "").await.unwrap(),
        TaskCreation::UnknownProject
    );
    assert_eq!(app.tasks.tasks(ProjectId::mint()).await.unwrap(), None);
}

#[tokio::test]
async fn the_user_moves_a_task_in_the_global_rank_and_each_project_lists_its_tasks_in_that_rank() {
    let app = App::new();
    let (work, home) = (project(&app, "Work").await, project(&app, "Home").await);
    task(&app, &work, "one").await;
    task(&app, &home, "dishes").await;
    let laundry = task(&app, &home, "laundry").await;
    task(&app, &work, "two").await;

    let moved = app.tasks.move_task(laundry.id, 0).await.unwrap().unwrap();

    assert_eq!(titles(&moved, |t| &t.title), ["laundry", "one", "dishes", "two"]);
    assert_eq!(
        titles(&app.tasks.tasks(home.id).await.unwrap().unwrap(), |t| &t.title),
        ["laundry", "dishes"]
    );
    assert_eq!(titles(&app.tasks.tasks(work.id).await.unwrap().unwrap(), |t| &t.title), ["one", "two"]);
    assert_eq!(app.tasks.move_task(TaskId::mint(), 0).await.unwrap(), None);
}
