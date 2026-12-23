use std::process::ExitCode;

use chrono::NaiveDate;
use clap::{Parser, Subcommand, ValueEnum};
use things::{
    Error, List, MoveTarget, NewProject, NewToDo, Osascript, Things, ToDoChange, TodosFilter, types::When,
};

#[derive(Parser)]
#[command(name = "things", about = "Talk to Things 3 via AppleScript")]
struct Cli {
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    List {
        #[arg(default_value = "today")]
        list: ListArg,
    },
    Todos {
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        area: Option<String>,
        #[arg(long)]
        tag: Option<String>,
    },
    Projects,
    Areas,
    Tags,
    Show {
        id: String,
    },
    Add {
        title: String,
        #[arg(long)]
        notes: Option<String>,
        #[arg(long, value_name = "WHEN")]
        when: Option<WhenArg>,
        #[arg(long, value_name = "YYYY-MM-DD")]
        deadline: Option<NaiveDate>,
        #[arg(long, value_delimiter = ',')]
        tags: Vec<String>,
        #[arg(long, value_name = "ID")]
        project: Option<String>,
        #[arg(long, value_name = "ID")]
        area: Option<String>,
    },
    AddProject {
        title: String,
        #[arg(long)]
        notes: Option<String>,
        #[arg(long, value_name = "WHEN")]
        when: Option<WhenArg>,
        #[arg(long, value_name = "YYYY-MM-DD")]
        deadline: Option<NaiveDate>,
        #[arg(long, value_delimiter = ',')]
        tags: Vec<String>,
        #[arg(long, value_name = "ID")]
        area: Option<String>,
    },
    Update {
        id: String,
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        notes: Option<String>,
        #[arg(long, value_name = "WHEN")]
        when: Option<WhenArg>,
        #[arg(long, value_name = "YYYY-MM-DD")]
        deadline: Option<NaiveDate>,
        #[arg(long, value_delimiter = ',')]
        tags: Option<Vec<String>>,
    },
    Complete {
        id: String,
    },
    Cancel {
        id: String,
    },
    Reopen {
        id: String,
    },
    Delete {
        id: String,
    },
    Move {
        id: String,
        #[arg(long)]
        to: String,
    },
}

#[derive(Clone, ValueEnum)]
enum ListArg {
    Inbox,
    Today,
    Upcoming,
    Anytime,
    Someday,
    Logbook,
    Trash,
}

impl From<ListArg> for List {
    fn from(a: ListArg) -> Self {
        match a {
            ListArg::Inbox => List::Inbox,
            ListArg::Today => List::Today,
            ListArg::Upcoming => List::Upcoming,
            ListArg::Anytime => List::Anytime,
            ListArg::Someday => List::Someday,
            ListArg::Logbook => List::Logbook,
            ListArg::Trash => List::Trash,
        }
    }
}

#[derive(Clone, ValueEnum)]
enum WhenArg {
    Today,
    Tomorrow,
    Evening,
    Someday,
    Anytime,
}

fn parse_when(arg: Option<WhenArg>) -> Option<When> {
    arg.map(|w| match w {
        WhenArg::Today => When::Today,
        WhenArg::Tomorrow => When::Tomorrow,
        WhenArg::Evening => When::Evening,
        WhenArg::Someday => When::Someday,
        WhenArg::Anytime => When::Anytime,
    })
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let client = Things::new(Osascript);

    let result = run(&cli, &client);
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("things: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: &Cli, client: &Things<Osascript>) -> Result<(), Error> {
    match &cli.command {
        Cmd::List { list } => {
            let items = client.list(list.clone().into())?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&items).unwrap());
            } else {
                for t in &items {
                    println!("[{}] {} ({})", status_char(&t.status), t.title, t.id);
                }
            }
        }
        Cmd::Todos { project, area, tag } => {
            let filter = if let Some(id) = project {
                TodosFilter::ProjectId(id.clone())
            } else if let Some(id) = area {
                TodosFilter::AreaId(id.clone())
            } else if let Some(t) = tag {
                TodosFilter::Tag(t.clone())
            } else {
                eprintln!("things todos: provide --project, --area, or --tag");
                return Ok(());
            };
            let items = client.todos(filter)?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&items).unwrap());
            } else {
                for t in &items {
                    println!("[{}] {} ({})", status_char(&t.status), t.title, t.id);
                }
            }
        }
        Cmd::Projects => {
            let items = client.projects()?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&items).unwrap());
            } else {
                for p in &items {
                    println!("[{}] {} ({})", status_char(&p.status), p.title, p.id);
                }
            }
        }
        Cmd::Areas => {
            let items = client.areas()?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&items).unwrap());
            } else {
                for a in &items {
                    println!("{} ({})", a.name, a.id);
                }
            }
        }
        Cmd::Tags => {
            let items = client.tags()?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&items).unwrap());
            } else {
                for t in &items {
                    println!("{t}");
                }
            }
        }
        Cmd::Show { id } => {
            let t = client.todo(id)?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&t).unwrap());
            } else {
                println!("Title:  {}", t.title);
                println!("Status: {:?}", t.status);
                if !t.notes.is_empty() {
                    println!("Notes:\n{}", t.notes);
                }
                if !t.tags.is_empty() {
                    println!("Tags:   {}", t.tags.join(", "));
                }
                if let Some(d) = t.due_date {
                    println!("Due:    {d}");
                }
                if let Some(p) = &t.project {
                    println!("Project: {} ({})", p.name, p.id);
                }
            }
        }
        Cmd::Add { title, notes, when, deadline, tags, project, area } => {
            let todo = client.add_todo(NewToDo {
                title: title.clone(),
                notes: notes.clone(),
                when: parse_when(when.clone()),
                deadline: *deadline,
                tags: tags.clone(),
                project_id: project.clone(),
                area_id: area.clone(),
            })?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&todo).unwrap());
            } else {
                println!("Created: {} ({})", todo.title, todo.id);
            }
        }
        Cmd::AddProject { title, notes, when, deadline, tags, area } => {
            let proj = client.add_project(NewProject {
                title: title.clone(),
                notes: notes.clone(),
                when: parse_when(when.clone()),
                deadline: *deadline,
                tags: tags.clone(),
                area_id: area.clone(),
            })?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&proj).unwrap());
            } else {
                println!("Created project: {} ({})", proj.title, proj.id);
            }
        }
        Cmd::Update { id, title, notes, when, deadline, tags } => {
            let todo = client.update_todo(
                id,
                ToDoChange {
                    title: title.clone(),
                    notes: notes.clone(),
                    when: parse_when(when.clone()),
                    deadline: deadline.map(Some),
                    tags: tags.clone(),
                },
            )?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&todo).unwrap());
            } else {
                println!("Updated: {} ({})", todo.title, todo.id);
            }
        }
        Cmd::Complete { id } => {
            client.complete(id)?;
            println!("Completed {id}");
        }
        Cmd::Cancel { id } => {
            client.cancel(id)?;
            println!("Cancelled {id}");
        }
        Cmd::Reopen { id } => {
            client.reopen(id)?;
            println!("Reopened {id}");
        }
        Cmd::Delete { id } => {
            client.delete(id)?;
            println!("Deleted {id} (moved to Trash)");
        }
        Cmd::Move { id, to } => {
            let target = match to.as_str() {
                "inbox" | "Inbox" => MoveTarget::List(List::Inbox),
                "today" | "Today" => MoveTarget::List(List::Today),
                "upcoming" | "Upcoming" => MoveTarget::List(List::Upcoming),
                "anytime" | "Anytime" => MoveTarget::List(List::Anytime),
                "someday" | "Someday" => MoveTarget::List(List::Someday),
                "logbook" | "Logbook" => MoveTarget::List(List::Logbook),
                "trash" | "Trash" => MoveTarget::List(List::Trash),
                project_id => MoveTarget::ProjectId(project_id.to_owned()),
            };
            client.move_to(id, target)?;
            println!("Moved {id} to {to}");
        }
    }
    Ok(())
}

fn status_char(s: &things::types::Status) -> char {
    use things::types::Status;
    match s {
        Status::Open => ' ',
        Status::Completed => 'x',
        Status::Canceled => '-',
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_when_with_explicit_arg_returns_when() {
        assert!(matches!(parse_when(Some(WhenArg::Today)), Some(When::Today)));
        assert!(matches!(parse_when(Some(WhenArg::Tomorrow)), Some(When::Tomorrow)));
        assert!(matches!(parse_when(Some(WhenArg::Evening)), Some(When::Evening)));
        assert!(matches!(parse_when(Some(WhenArg::Someday)), Some(When::Someday)));
        assert!(matches!(parse_when(Some(WhenArg::Anytime)), Some(When::Anytime)));
    }

    #[test]
    fn parse_when_without_arg_returns_none_regardless_of_deadline() {
        assert!(parse_when(None).is_none());
    }
}
