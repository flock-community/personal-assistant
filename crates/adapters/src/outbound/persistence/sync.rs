use chrono::NaiveDate;
use pa_application::port::outbound::{
    LinkedItem, LinkedProject, StoreError, SyncStore, TOKEN_KEY, UnsentItem,
};
use pa_domain::model::{ApprovalId, ProjectId, SubtaskId, TaskId};
use pa_domain::tasks::{
    Author, Change, Consent, ExtensionSettings, Fields, Kept, Notice, PendingChange, RemoteProject,
    RemoteTask, Replaced, linked_title,
};
use rusqlite::{OptionalExtension, params};
use uuid::Uuid;

use super::SqliteStore;
use super::codec::{Id, decode_instant, encode_instant, project_id, subtask_id, task_id};
use super::tasks::{remove, remove_subtask, replaced_from_json, replaced_to_json, select_subtask};

impl SyncStore for SqliteStore {
    fn extension_settings(&self, connector: &str) -> Result<ExtensionSettings, StoreError> {
        self.with(|c| {
            let row = c
                .query_row(
                    "SELECT connected_at, keep_all, chosen, interval_minutes, consent_version, approval_id
                     FROM extension_settings WHERE connector = ?1",
                    [connector],
                    |r| {
                        Ok((
                            r.get::<_, Option<i64>>(0)?,
                            r.get::<_, bool>(1)?,
                            r.get::<_, String>(2)?,
                            r.get::<_, u32>(3)?,
                            r.get::<_, Option<u32>>(4)?,
                            r.get::<_, Option<Id>>(5)?,
                        ))
                    },
                )
                .optional()?;
            Ok(row.map_or_else(
                ExtensionSettings::default,
                |(connected_at, keep_all, chosen, interval_minutes, version, approval)| ExtensionSettings {
                    connected_at: connected_at.map(decode_instant),
                    consent: version
                        .zip(approval)
                        .map(|(version, id)| Consent { id: ApprovalId(id.0), version }),
                    kept: if keep_all {
                        Kept::All
                    } else {
                        Kept::Some(serde_json::from_str(&chosen).unwrap_or_default())
                    },
                    interval_minutes,
                },
            ))
        })
    }

    fn save_extension_settings(
        &self,
        connector: &str,
        settings: &ExtensionSettings,
    ) -> Result<(), StoreError> {
        let (keep_all, chosen) = match &settings.kept {
            Kept::All => (true, "[]".to_string()),
            Kept::Some(ids) => (false, serde_json::to_string(ids).unwrap_or_else(|_| "[]".into())),
        };
        self.with(|c| {
            c.execute(
                "INSERT INTO extension_settings (connector, connected_at, keep_all, chosen, interval_minutes, consent_version, approval_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT (connector) DO UPDATE SET connected_at = ?2, keep_all = ?3, chosen = ?4, interval_minutes = ?5,
                     consent_version = ?6, approval_id = ?7",
                params![
                    connector,
                    settings.connected_at.map(encode_instant),
                    keep_all,
                    chosen,
                    settings.interval_minutes,
                    settings.consent.map(|c| c.version),
                    settings.consent.map(|c| Id(c.id.0))
                ],
            )
        })
        .map(drop)
    }

    fn sync_point(&self, connector: &str) -> Result<Option<String>, StoreError> {
        self.with(|c| {
            c.query_row("SELECT point FROM sync_points WHERE connector = ?1", [connector], |r| r.get(0))
                .optional()
        })
    }

    fn save_sync_point(&self, connector: &str, point: &str) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                "INSERT INTO sync_points (connector, point) VALUES (?1, ?2)
                 ON CONFLICT (connector) DO UPDATE SET point = ?2",
                params![connector, point],
            )
        })
        .map(drop)
    }

    fn clear_sync_point(&self, connector: &str) -> Result<(), StoreError> {
        self.with(|c| c.execute("DELETE FROM sync_points WHERE connector = ?1", [connector])).map(drop)
    }

    fn put_linked_project(
        &self,
        connector: &str,
        connector_name: &str,
        project: &RemoteProject,
    ) -> Result<ProjectId, StoreError> {
        self.atomic(|c| {
            let known: Option<Id> = c
                .query_row(
                    "SELECT id FROM projects WHERE connector = ?1 AND external_id = ?2",
                    params![connector, project.id],
                    |r| r.get(0),
                )
                .optional()?;
            let taken: bool = c.query_row(
                "SELECT EXISTS (SELECT 1 FROM projects WHERE title = ?1 AND id IS NOT ?2)",
                params![project.name, known],
                |r| r.get(0),
            )?;
            let title = linked_title(connector_name, &project.name, taken);
            if let Some(id) = known {
                c.execute(
                    "UPDATE projects SET title = ?1, archived = ?2 WHERE id = ?3",
                    params![title, project.archived, id],
                )?;
                return Ok(project_id(id));
            }
            let id = ProjectId::mint();
            c.execute(
                "INSERT INTO projects (id, title, description, archived, position, connector, external_id)
                 SELECT ?1, ?2, '', ?3, coalesce(max(position) + 1, 0), ?4, ?5 FROM projects",
                params![Id(id.0), title, project.archived, connector, project.id],
            )?;
            Ok(id)
        })
    }

    fn put_connector_project(&self, connector: &str, project: &RemoteProject) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                "INSERT INTO connector_projects (connector, external_id, name) VALUES (?1, ?2, ?3)
                 ON CONFLICT (connector, external_id) DO UPDATE SET name = ?3",
                params![connector, project.id, project.name],
            )
        })
        .map(drop)
    }

    fn connector_projects(&self, connector: &str) -> Result<Vec<RemoteProject>, StoreError> {
        self.with(|c| {
            c.prepare("SELECT external_id, name FROM connector_projects WHERE connector = ?1 ORDER BY name")?
                .query_map([connector], |r| {
                    Ok(RemoteProject { id: r.get(0)?, name: r.get(1)?, archived: false })
                })?
                .collect()
        })
    }

    fn linked_projects(&self, connector: &str) -> Result<Vec<LinkedProject>, StoreError> {
        self.with(|c| {
            c.prepare(
                "SELECT id, external_id, archived FROM projects WHERE connector = ?1 ORDER BY position",
            )?
            .query_map([connector], |r| {
                Ok(LinkedProject { id: project_id(r.get(0)?), external_id: r.get(1)?, archived: r.get(2)? })
            })?
            .collect()
        })
    }

    fn linked(&self, connector: &str) -> Result<Vec<LinkedItem>, StoreError> {
        self.with(|c| {
            let of = |sql: &str| -> rusqlite::Result<Vec<LinkedItem>> {
                c.prepare(sql)?
                    .query_map([connector], |r| {
                        let agreed_title: Option<String> = r.get(7)?;
                        let agreed = match agreed_title {
                            Some(title) => Some(Fields {
                                title,
                                description: r.get::<_, Option<String>>(8)?.unwrap_or_default(),
                                due: day(r.get(9)?)?,
                            }),
                            None => None,
                        };
                        Ok(LinkedItem {
                            local_id: r.get::<_, Id>(11)?.0.to_string(),
                            external_id: r.get(0)?,
                            title: r.get(1)?,
                            done: r.get(2)?,
                            project: r.get(3)?,
                            description: r.get(4)?,
                            due: day(r.get(5)?)?,
                            repeats: r.get(6)?,
                            agreed,
                            replaced: replaced_from_json(r.get(10)?),
                            task: r.get::<_, Option<Id>>(12)?.map(|id| id.0.to_string()),
                            parent: r.get(13)?,
                        })
                    })?
                    .collect()
            };
            let mut items = of("SELECT t.external_id, t.title, t.done, CASE WHEN p.connector = ?1 THEN p.external_id END,
                                       t.description, t.due, t.repeats, t.agreed_title, t.agreed_description, t.agreed_due, t.replaced, t.id,
                                       NULL, NULL
                                FROM tasks t LEFT JOIN projects p ON p.id = t.project_id
                                WHERE t.connector = ?1 ORDER BY t.position")?;
            items.extend(of("SELECT s.external_id, s.title, s.done, CASE WHEN p.connector = ?1 THEN p.external_id END,
                                    s.description, s.due, s.repeats, s.agreed_title, s.agreed_description, s.agreed_due, s.replaced, s.id,
                                    s.task_id, s.parent_external_id
                             FROM subtasks s JOIN tasks t ON t.id = s.task_id LEFT JOIN projects p ON p.id = t.project_id
                             WHERE s.connector = ?1 ORDER BY t.position, s.position")?);
            Ok(items)
        })
    }

    fn stored_connectors(&self) -> Result<Vec<String>, StoreError> {
        self.with(|c| {
            c.prepare(
                "SELECT connector FROM projects WHERE connector IS NOT NULL
                 UNION SELECT connector FROM tasks WHERE connector IS NOT NULL
                 UNION SELECT connector FROM subtasks WHERE connector IS NOT NULL
                 UNION SELECT connector FROM pending_changes
                 UNION SELECT connector FROM extension_settings WHERE connected_at IS NOT NULL
                 UNION SELECT extension FROM extension_storage WHERE key = ?1
                 ORDER BY 1",
            )?
            .query_map([TOKEN_KEY], |r| r.get(0))?
            .collect()
        })
    }

    fn pending_changes(&self) -> Result<Vec<PendingChange>, StoreError> {
        self.with(|c| {
            c.prepare(
                "SELECT connector, external_id, kind, flag, write_key, made_by, made_at, attempts, tried_key, tried_flag,
                        tried_edit
                 FROM pending_changes ORDER BY rowid",
            )?
            .query_map([], |r| {
                let kind: String = r.get(2)?;
                let flag: Option<bool> = r.get(3)?;
                let change = match (kind.as_str(), flag) {
                    ("done", Some(done)) => Change::Done(done),
                    ("edit", _) => Change::Edit,
                    ("create", _) => Change::Create,
                    ("delete", _) => Change::Delete,
                    // A kind a later version stores, or a row the table's check does not allow.
                    _ => {
                        return Err(rusqlite::Error::FromSqlConversionFailure(
                            2,
                            rusqlite::types::Type::Text,
                            format!("an unknown kind of change: {kind}").into(),
                        ));
                    }
                };
                Ok(PendingChange {
                    connector: r.get(0)?,
                    external_id: r.get(1)?,
                    change,
                    key: r.get(4)?,
                    author: if r.get::<_, String>(5)? == "user" { Author::User } else { Author::Model },
                    made_at: decode_instant(r.get(6)?),
                    attempts: r.get(7)?,
                    tried: r.get::<_, Option<String>>(8)?.zip(r.get::<_, Option<bool>>(9)?),
                    tried_edit: replaced_from_json(r.get(10)?),
                })
            })?
            .collect()
        })
    }

    fn add_change(&self, change: &PendingChange) -> Result<(), StoreError> {
        let (kind, flag) = match change.change {
            Change::Done(done) => ("done", Some(done)),
            Change::Edit => ("edit", None),
            Change::Create => ("create", None),
            Change::Delete => ("delete", None),
        };
        self.with(|c| {
            c.execute(
                "INSERT INTO pending_changes
                     (write_key, connector, external_id, kind, flag, made_by, made_at, attempts, tried_key, tried_flag,
                      tried_edit)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    change.key,
                    change.connector,
                    change.external_id,
                    kind,
                    flag,
                    if change.author == Author::User { "user" } else { "model" },
                    encode_instant(change.made_at),
                    change.attempts,
                    change.tried.as_ref().map(|(key, _)| key),
                    change.tried.as_ref().map(|(_, done)| done),
                    replaced_to_json(&change.tried_edit)
                ],
            )
        })
        .map(drop)
    }

    fn remove_change(&self, key: &str) -> Result<(), StoreError> {
        self.with(|c| c.execute("DELETE FROM pending_changes WHERE write_key = ?1", [key])).map(drop)
    }

    fn note_attempt(&self, key: &str, sent: &Replaced) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                "UPDATE pending_changes SET attempts = attempts + 1,
                     tried_key = CASE WHEN kind = 'delete' THEN tried_key WHEN flag IS NULL THEN NULL ELSE write_key END,
                     tried_flag = CASE WHEN kind = 'delete' THEN tried_flag ELSE flag END,
                     tried_edit = ?2
                 WHERE write_key = ?1",
                params![key, replaced_to_json(sent)],
            )
        })
        .map(drop)
    }

    fn restore_attempt(&self, change: &PendingChange) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                "UPDATE pending_changes SET attempts = ?2, tried_key = ?3, tried_flag = ?4, tried_edit = ?5
                 WHERE write_key = ?1",
                params![
                    change.key,
                    change.attempts,
                    change.tried.as_ref().map(|(key, _)| key),
                    change.tried.as_ref().map(|(_, done)| done),
                    replaced_to_json(&change.tried_edit)
                ],
            )
        })
        .map(drop)
    }

    fn save_agreed(
        &self,
        connector: &str,
        external_id: &str,
        agreed: &Fields,
        replaced: &Replaced,
    ) -> Result<(), StoreError> {
        self.atomic(|c| {
            for table in ["tasks", "subtasks"] {
                c.execute(
                    &format!(
                        "UPDATE {table} SET agreed_title = ?3, agreed_description = ?4, agreed_due = ?5, replaced = ?6
                         WHERE connector = ?1 AND external_id = ?2"
                    ),
                    params![
                        connector,
                        external_id,
                        agreed.title,
                        agreed.description,
                        agreed.due.map(|d| d.to_string()),
                        replaced_to_json(replaced)
                    ],
                )?;
            }
            Ok(())
        })
    }

    fn unsent_item(&self, connector: &str, local_id: &str) -> Result<Option<UnsentItem>, StoreError> {
        self.with(|c| {
            let task = c
                .query_row(
                    "SELECT t.title, t.description, t.due, t.done, CASE WHEN p.connector = ?1 THEN p.external_id END
                     FROM tasks t LEFT JOIN projects p ON p.id = t.project_id
                     WHERE t.id = ?2 AND t.connector IS NULL",
                    params![connector, local_id],
                    |r| {
                        Ok(UnsentItem {
                            title: r.get(0)?,
                            description: r.get(1)?,
                            due: day(r.get(2)?)?,
                            done: r.get(3)?,
                            project: r.get(4)?,
                            task: None,
                            parent: None,
                        })
                    },
                )
                .optional()?;
            if task.is_some() {
                return Ok(task);
            }
            c.query_row(
                "SELECT s.title, s.description, s.due, s.done, CASE WHEN p.connector = ?1 THEN p.external_id END,
                        s.task_id, CASE WHEN t.connector = ?1 THEN t.external_id END
                 FROM subtasks s JOIN tasks t ON t.id = s.task_id LEFT JOIN projects p ON p.id = t.project_id
                 WHERE s.id = ?2 AND s.connector IS NULL",
                params![connector, local_id],
                |r| {
                    Ok(UnsentItem {
                        title: r.get(0)?,
                        description: r.get(1)?,
                        due: day(r.get(2)?)?,
                        done: r.get(3)?,
                        project: r.get(4)?,
                        task: Some(r.get::<_, Id>(5)?.0.to_string()),
                        parent: r.get(6)?,
                    })
                },
            )
            .optional()
        })
    }

    fn link_created(&self, connector: &str, local_id: &str, task: &RemoteTask) -> Result<bool, StoreError> {
        self.atomic(|c| {
            let agreed_due = task.due.map(|d| d.to_string());
            let is_task: bool = c.query_row(
                "SELECT EXISTS (SELECT 1 FROM tasks WHERE id = ?1 AND connector IS NULL)",
                [local_id],
                |r| r.get(0),
            )?;
            let is_subtask: bool = c.query_row(
                "SELECT EXISTS (SELECT 1 FROM subtasks WHERE id = ?1 AND connector IS NULL)",
                [local_id],
                |r| r.get(0),
            )?;
            if !is_task && !is_subtask {
                return Ok(false);
            }
            // A read brought the new task in before this answer: that copy goes, and the original takes its place.
            let copy_task: Option<Id> = c
                .query_row(
                    "SELECT id FROM tasks WHERE connector = ?1 AND external_id = ?2 AND id != ?3",
                    params![connector, task.id, local_id],
                    |r| r.get(0),
                )
                .optional()?;
            let copy_subtask = linked_subtask(c, connector, &task.id)?.filter(|s| s.id.to_string() != local_id);
            if let Some(copy) = &copy_subtask {
                remove_subtask(c, copy)?;
            }
            if let Some(copy) = copy_task {
                // Its linked Subtasks belong to the original; the rest of its rows go with it.
                if is_task {
                    let under = Id(Uuid::parse_str(local_id).map_err(|e| {
                        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
                    })?);
                    c.execute(
                        "UPDATE subtasks SET position = position + (SELECT count(*) FROM subtasks WHERE task_id = ?2),
                                task_id = ?2
                         WHERE task_id = ?1 AND connector = ?3",
                        params![copy, under, connector],
                    )?;
                }
                c.execute("DELETE FROM subtasks WHERE task_id = ?1", [&copy])?;
                remove(c, "tasks", copy.0)?;
            }
            if is_task {
                c.execute(
                    "UPDATE tasks SET connector = ?1, external_id = ?2, repeats = ?3, agreed_title = ?4,
                         agreed_description = ?5, agreed_due = ?6, replaced = NULL WHERE id = ?7",
                    params![
                        connector,
                        task.id,
                        task.repeats,
                        task.title,
                        task.description,
                        agreed_due,
                        local_id
                    ],
                )?;
            } else {
                c.execute(
                    "UPDATE subtasks SET connector = ?1, external_id = ?2, repeats = ?3, agreed_title = ?4,
                         agreed_description = ?5, agreed_due = ?6, replaced = NULL, parent_external_id = ?8 WHERE id = ?7",
                    params![
                        connector,
                        task.id,
                        task.repeats,
                        task.title,
                        task.description,
                        agreed_due,
                        local_id,
                        task.parent
                    ],
                )?;
            }
            Ok(true)
        })
    }

    fn delete_unsent(&self, local_id: &str) -> Result<bool, StoreError> {
        self.atomic(|c| {
            let task: Option<Id> = c
                .query_row("SELECT id FROM tasks WHERE id = ?1 AND connector IS NULL", [local_id], |r| {
                    r.get(0)
                })
                .optional()?;
            if let Some(id) = task {
                c.execute("DELETE FROM subtasks WHERE task_id = ?1", [&id])?;
                remove(c, "tasks", id.0)?;
                return Ok(true);
            }
            let subtask: Option<Id> = c
                .query_row("SELECT id FROM subtasks WHERE id = ?1 AND connector IS NULL", [local_id], |r| {
                    r.get(0)
                })
                .optional()?;
            match subtask.and_then(|id| select_subtask(c, subtask_id(id)).transpose()) {
                Some(subtask) => remove_subtask(c, &subtask?).map(|()| true),
                None => Ok(false),
            }
        })
    }

    fn set_notice(
        &self,
        connector: &str,
        external_id: &str,
        notice: Option<Notice>,
    ) -> Result<(), StoreError> {
        let text = notice.map(|notice| match notice {
            Notice::DeleteFailed => "delete-failed",
            Notice::ChangedAtConnector => "changed-at-connector",
        });
        self.atomic(|c| {
            for table in ["tasks", "subtasks"] {
                c.execute(
                    &format!("UPDATE {table} SET notice = ?3 WHERE connector = ?1 AND external_id = ?2"),
                    params![connector, external_id, text],
                )?;
            }
            Ok(())
        })
    }

    fn complete_linked(&self, connector: &str, external_id: &str) -> Result<bool, StoreError> {
        self.atomic(|c| {
            let link = params![connector, external_id];
            let tasks =
                c.execute("UPDATE tasks SET done = 1 WHERE connector = ?1 AND external_id = ?2", link)?;
            let subtasks =
                c.execute("UPDATE subtasks SET done = 1 WHERE connector = ?1 AND external_id = ?2", link)?;
            Ok(tasks + subtasks > 0)
        })
    }

    fn delete_linked(&self, connector: &str, external_id: &str) -> Result<bool, StoreError> {
        self.atomic(|c| {
            let task: Option<Id> = c
                .query_row(
                    "SELECT id FROM tasks WHERE connector = ?1 AND external_id = ?2",
                    params![connector, external_id],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(id) = task {
                c.execute("DELETE FROM subtasks WHERE task_id = ?1", [&id])?;
                remove(c, "tasks", id.0)?;
                return Ok(true);
            }
            let subtask: Option<Id> = c
                .query_row(
                    "SELECT id FROM subtasks WHERE connector = ?1 AND external_id = ?2",
                    params![connector, external_id],
                    |r| r.get(0),
                )
                .optional()?;
            match subtask.and_then(|id| select_subtask(c, subtask_id(id)).transpose()) {
                Some(subtask) => remove_subtask(c, &subtask?).map(|()| true),
                None => Ok(false),
            }
        })
    }

    fn unlink_project(&self, connector: &str, external_id: &str) -> Result<(), StoreError> {
        self.atomic(|c| {
            let Some(project) = linked_project_id(c, connector, external_id)? else { return Ok(()) };
            c.execute(
                "UPDATE subtasks SET connector = NULL, external_id = NULL, repeats = NULL, parent_external_id = NULL
                 WHERE connector = ?1 AND task_id IN (SELECT id FROM tasks WHERE project_id = ?2)",
                params![connector, project],
            )?;
            c.execute(
                "UPDATE tasks SET connector = NULL, external_id = NULL, repeats = NULL
                 WHERE connector = ?1 AND project_id = ?2",
                params![connector, project],
            )?;
            c.execute("UPDATE projects SET connector = NULL, external_id = NULL WHERE id = ?1", [project])?;
            Ok(())
        })
    }

    fn remove_linked_project(&self, connector: &str, external_id: &str) -> Result<(), StoreError> {
        self.atomic(|c| {
            let Some(project) = linked_project_id(c, connector, external_id)? else { return Ok(()) };
            let tasks: Vec<Id> = c
                .prepare(
                    "SELECT id FROM tasks WHERE connector = ?1 AND project_id = ?2 ORDER BY position DESC",
                )?
                .query_map(params![connector, project], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            for task in tasks {
                c.execute("DELETE FROM subtasks WHERE task_id = ?1", [&task])?;
                remove(c, "tasks", task.0)?;
            }
            c.execute("UPDATE tasks SET project_id = NULL WHERE project_id = ?1", [&project])?;
            remove(c, "projects", project.0)?;
            Ok(())
        })
    }

    fn unlink_linked(&self, connector: &str, external_id: &str) -> Result<bool, StoreError> {
        self.atomic(|c| {
            let link = params![connector, external_id];
            let tasks = c.execute(
                "UPDATE tasks SET connector = NULL, external_id = NULL, repeats = NULL
                 WHERE connector = ?1 AND external_id = ?2",
                link,
            )?;
            let subtasks = c.execute(
                "UPDATE subtasks SET connector = NULL, external_id = NULL, repeats = NULL, parent_external_id = NULL
                 WHERE connector = ?1 AND external_id = ?2",
                link,
            )?;
            Ok(tasks + subtasks > 0)
        })
    }

    fn delete_linked_project(&self, connector: &str, external_id: &str) -> Result<bool, StoreError> {
        self.atomic(|c| {
            let project: Option<Id> = c
                .query_row(
                    "SELECT id FROM projects WHERE connector = ?1 AND external_id = ?2",
                    params![connector, external_id],
                    |r| r.get(0),
                )
                .optional()?;
            let Some(id) = project else { return Ok(false) };
            let left: i64 = c.query_row(
                "SELECT count(*) FROM tasks WHERE project_id = ?1 AND connector IS NOT NULL",
                [&id],
                |r| r.get(0),
            )?;
            if left > 0 {
                return Ok(false);
            }
            c.execute("UPDATE tasks SET project_id = NULL WHERE project_id = ?1", [&id])?;
            remove(c, "projects", id.0)?;
            Ok(true)
        })
    }

    fn drop_connector_project(&self, connector: &str, id: &str) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                "DELETE FROM connector_projects WHERE connector = ?1 AND external_id = ?2",
                params![connector, id],
            )
        })
        .map(drop)
    }

    fn top_level_of(&self, connector: &str, external_id: &str) -> Result<Option<TaskId>, StoreError> {
        self.with(|c| {
            c.query_row(
                "SELECT id FROM tasks WHERE connector = ?1 AND external_id = ?2
                 UNION ALL SELECT task_id FROM subtasks WHERE connector = ?1 AND external_id = ?2",
                params![connector, external_id],
                |r| r.get(0).map(task_id),
            )
            .optional()
        })
    }

    fn put_linked_subtask(
        &self,
        connector: &str,
        parent: TaskId,
        task: &RemoteTask,
    ) -> Result<SubtaskId, StoreError> {
        self.atomic(|c| {
            let due = task.due.map(|day| day.to_string());
            // A Linked Task that became a sub-task at the Connector: its Subtasks move to `parent`, and the Task goes.
            let became: Option<Id> = c
                .query_row(
                    "SELECT id FROM tasks WHERE connector = ?1 AND external_id = ?2",
                    params![connector, task.id],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(old) = became.filter(|old| old.0 != parent.0) {
                let before: i64 = c.query_row(
                    "SELECT count(*) FROM subtasks WHERE task_id = ?1",
                    [Id(parent.0)],
                    |r| r.get(0),
                )?;
                c.execute(
                    "UPDATE subtasks SET position = position + ?3, task_id = ?2 WHERE task_id = ?1",
                    params![old, Id(parent.0), before],
                )?;
                remove(c, "tasks", old.0)?;
            }
            if let Some(known) = linked_subtask(c, connector, &task.id)? {
                if known.task != parent {
                    remove_subtask(c, &known)?;
                } else {
                    c.execute(
                        "UPDATE subtasks SET title = ?1, description = ?2, done = ?3, due = ?4, repeats = ?5, parent_external_id = ?6
                         WHERE id = ?7",
                        params![task.title, task.description, task.done, due, task.repeats, task.parent, Id(known.id.0)],
                    )?;
                    follow(c, connector, &task.id, Id(parent.0))?;
                    return Ok(known.id);
                }
            }
            let id = SubtaskId::mint();
            c.execute(
                "INSERT INTO subtasks (id, task_id, title, description, done, due, position, connector, external_id, repeats, parent_external_id)
                 SELECT ?1, ?2, ?3, ?4, ?5, ?6, coalesce(max(position) + 1, 0), ?7, ?8, ?9, ?10 FROM subtasks WHERE task_id = ?2",
                params![
                    Id(id.0),
                    Id(parent.0),
                    task.title,
                    task.description,
                    task.done,
                    due,
                    connector,
                    task.id,
                    task.repeats,
                    task.parent
                ],
            )?;
            follow(c, connector, &task.id, Id(parent.0))?;
            Ok(id)
        })
    }

    fn put_linked_task(
        &self,
        connector: &str,
        project: ProjectId,
        task: &RemoteTask,
    ) -> Result<TaskId, StoreError> {
        self.atomic(|c| {
            let known: Option<Id> = c
                .query_row(
                    "SELECT id FROM tasks WHERE connector = ?1 AND external_id = ?2",
                    params![connector, task.id],
                    |r| r.get(0),
                )
                .optional()?;
            let due = task.due.map(|day| day.to_string());
            if let Some(id) = known {
                c.execute(
                    "UPDATE tasks SET project_id = ?1, title = ?2, description = ?3, done = ?4, due = ?5, repeats = ?6
                     WHERE id = ?7",
                    params![Id(project.0), task.title, task.description, task.done, due, task.repeats, id],
                )?;
                return Ok(task_id(id));
            }
            // A linked Subtask that became a top-level task at the Connector: the Subtask goes, the Task is new.
            if let Some(subtask) = linked_subtask(c, connector, &task.id)? {
                remove_subtask(c, &subtask)?;
            }
            let id = TaskId::mint();
            c.execute(
                "INSERT INTO tasks (id, project_id, title, description, done, due, position, connector, external_id, repeats)
                 SELECT ?1, ?2, ?3, ?4, ?5, ?6, coalesce(max(position) + 1, 0), ?7, ?8, ?9 FROM tasks",
                params![
                    Id(id.0),
                    Id(project.0),
                    task.title,
                    task.description,
                    task.done,
                    due,
                    connector,
                    task.id,
                    task.repeats
                ],
            )?;
            follow(c, connector, &task.id, Id(id.0))?;
            Ok(id)
        })
    }
}

fn linked_project_id(
    c: &rusqlite::Connection,
    connector: &str,
    external_id: &str,
) -> rusqlite::Result<Option<Id>> {
    c.query_row(
        "SELECT id FROM projects WHERE connector = ?1 AND external_id = ?2",
        params![connector, external_id],
        |r| r.get(0),
    )
    .optional()
}

fn linked_subtask(
    c: &rusqlite::Connection,
    connector: &str,
    external_id: &str,
) -> rusqlite::Result<Option<pa_domain::tasks::Subtask>> {
    let id: Option<Id> = c
        .query_row(
            "SELECT id FROM subtasks WHERE connector = ?1 AND external_id = ?2",
            params![connector, external_id],
            |r| r.get(0),
        )
        .optional()?;
    id.map_or(Ok(None), |id| select_subtask(c, subtask_id(id)))
}

/// The Subtasks below the task `external_id` at the Connector (by `parent_external_id`, at any depth) that are not
/// under the Task `under` go there, after the Subtasks it has, in their order. Used when that task changed kind or
/// moved: a delta names it and not the tasks below it.
fn follow(c: &rusqlite::Connection, connector: &str, external_id: &str, under: Id) -> rusqlite::Result<()> {
    let next: i64 = c.query_row(
        "SELECT coalesce(max(position) + 1, 0) FROM subtasks WHERE task_id = ?1",
        [&under],
        |r| r.get(0),
    )?;
    c.execute(
        "WITH RECURSIVE below(id, ext) AS (
             SELECT id, external_id FROM subtasks WHERE connector = ?1 AND parent_external_id = ?2
             UNION
             SELECT s.id, s.external_id FROM subtasks s JOIN below b ON s.parent_external_id = b.ext
             WHERE s.connector = ?1
         )
         UPDATE subtasks SET task_id = ?3, position = position + ?4
         WHERE id IN (SELECT id FROM below) AND task_id != ?3",
        params![connector, external_id, under, next],
    )?;
    Ok(())
}

fn day(text: Option<String>) -> rusqlite::Result<Option<NaiveDate>> {
    text.map(|day| day.parse::<NaiveDate>())
        .transpose()
        .map_err(|e| rusqlite::Error::FromSqlConversionFailure(5, rusqlite::types::Type::Text, Box::new(e)))
}
