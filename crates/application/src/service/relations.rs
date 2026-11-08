use std::sync::Arc;

use async_trait::async_trait;
use pa_domain::model::{Relation, RelationId, Subject};

use super::{NotebookService, Ports};
use crate::port::inbound::{RelationLink, RelationSummary, Relations, RenameOutcome};
use crate::port::outbound::StoreError;

pub struct RelationService {
    ports: Ports,
    notebook: Arc<NotebookService>,
}

impl RelationService {
    pub fn new(ports: Ports, notebook: Arc<NotebookService>) -> Self {
        Self { ports, notebook }
    }
}

#[async_trait]
impl Relations for RelationService {
    async fn list(&self) -> Result<Vec<RelationSummary>, StoreError> {
        let relations = self.ports.relations.all()?;
        let ids: Vec<RelationId> = relations.iter().map(|r| r.id).collect();
        let facts = self.ports.facts.find_by_relations(&ids)?;
        let name = |id: RelationId| relations.iter().find(|r| r.id == id).map(|r| r.name.clone());
        Ok(relations
            .iter()
            .map(|relation| RelationSummary {
                relation: relation.clone(),
                facts: facts
                    .iter()
                    .filter(|f| f.linked_to.is_none() && f.subject == Subject::Relation(relation.id))
                    .count(),
                links: facts
                    .iter()
                    .filter(|f| {
                        f.is_current() && f.linked_to.is_some() && f.relations().contains(&relation.id)
                    })
                    .filter_map(|f| {
                        let other = f.relations().into_iter().find(|id| *id != relation.id)?;
                        Some(RelationLink { fact_id: f.id, name: name(other)? })
                    })
                    .collect(),
            })
            .collect())
    }

    /// The Notebook names a Relation's page after it, so the page moves to the new name.
    async fn rename(&self, id: RelationId, name: &str) -> Result<RenameOutcome, StoreError> {
        let relations = &self.ports.relations;
        let Some(relation) = relations.find(id)? else { return Ok(RenameOutcome::Unknown) };
        if let Some(other) =
            relations.all()?.into_iter().find(|r| r.id != id && r.name.to_lowercase() == name.to_lowercase())
        {
            return Ok(RenameOutcome::Taken(other));
        }
        relations.rename(id, name)?;
        tracing::debug!(relation = %id, "renamed relation");
        self.notebook.update_in_background();
        Ok(RenameOutcome::Renamed(Relation { name: name.to_string(), ..relation }))
    }
}
