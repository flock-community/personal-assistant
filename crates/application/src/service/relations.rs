use std::sync::Arc;

use async_trait::async_trait;
use pa_domain::model::{Fact, RelationId, Subject};

use super::{NotebookService, Ports};
use crate::port::inbound::{Notebook, RelationLink, RelationListing, Relations, Rename};
use crate::port::outbound::{RelationRename, StoreError};

/// The people in the user's life as the client lists them, and the rename of a misheard name (ADR 0033). Erase of a
/// Relation is the Erase service's.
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
    async fn list(&self) -> Result<Vec<RelationListing>, StoreError> {
        let relations = self.ports.relations.all()?;
        let ids: Vec<RelationId> = relations.iter().map(|r| r.id).collect();
        let held = self.ports.facts.find_by_relations(&ids)?;
        let named = |id: RelationId| relations.iter().find(|r| r.id == id).cloned();
        Ok(relations
            .iter()
            .map(|relation| {
                let facts = held
                    .iter()
                    .filter(|f| f.linked_to.is_none() && f.subject == Subject::Relation(relation.id))
                    .count();
                let links = held
                    .iter()
                    .filter(|f| {
                        f.is_current() && f.linked_to.is_some() && f.relations().contains(&relation.id)
                    })
                    .filter_map(|f| {
                        let other = f.relations().into_iter().find(|id| *id != relation.id)?;
                        Some(RelationLink { fact: f.clone(), other: named(other)? })
                    })
                    .collect();
                RelationListing { relation: relation.clone(), facts, links }
            })
            .collect())
    }

    async fn held(&self, id: RelationId) -> Result<Option<Vec<Fact>>, StoreError> {
        if self.ports.relations.find(id)?.is_none() {
            return Ok(None);
        }
        self.ports.facts.find_by_relations(&[id]).map(Some)
    }

    /// The Notebook names a Relation's page after it, so the page moves before this returns.
    async fn rename(&self, id: RelationId, name: &str) -> Result<Rename, StoreError> {
        let name = name.trim();
        if name.is_empty() {
            return Ok(Rename::Blank);
        }
        Ok(match self.ports.relations.rename(id, name)? {
            RelationRename::Renamed(relation) => {
                tracing::debug!(relation = %id, "renamed a relation");
                self.notebook.update().await;
                Rename::Renamed(relation)
            }
            RelationRename::Unknown => Rename::Unknown,
            RelationRename::Taken(other) => Rename::Taken(other),
        })
    }
}
