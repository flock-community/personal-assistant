use std::sync::Arc;

use async_trait::async_trait;
use pa_domain::address::{mail_address, mail_query};
use pa_domain::model::{Fact, RelationId, Subject, linked_relations};

use super::{NotebookService, Ports, gmail_connected};
use crate::port::inbound::{AddressChange, Notebook, RelationLink, RelationListing, Relations, Rename};
use crate::port::outbound::{AddressAdd, RelationRename, StoreError};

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
        let addresses = self.ports.relations.addresses()?;
        let current_links = self.ports.facts.find_current_links()?;
        let gmail = gmail_connected(&self.ports);
        let held_by = |ids: &[RelationId]| -> Vec<String> {
            addresses.iter().filter(|(_, holder)| ids.contains(holder)).map(|(a, _)| a.clone()).collect()
        };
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
                let searched = held_by(&linked_relations(&[relation.id], &current_links));
                RelationListing {
                    relation: relation.clone(),
                    facts,
                    links,
                    addresses: held_by(&[relation.id]),
                    mail_query: (gmail && !searched.is_empty()).then(|| mail_query(&searched)),
                }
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

    async fn add_address(&self, id: RelationId, address: &str) -> Result<AddressChange, StoreError> {
        let Some(address) = mail_address(address) else { return Ok(AddressChange::Invalid) };
        match self.ports.relations.add_address(id, &address)? {
            AddressAdd::Added => self.changed(id).await,
            AddressAdd::Unknown => Ok(AddressChange::Unknown),
            AddressAdd::Taken(other) => Ok(AddressChange::Taken(other)),
        }
    }

    async fn remove_address(&self, id: RelationId, address: &str) -> Result<AddressChange, StoreError> {
        if self.ports.relations.remove_address(id, &address.trim().to_lowercase())? {
            return self.changed(id).await;
        }
        let exists = self.ports.relations.find(id)?.is_some();
        Ok(if exists { AddressChange::NotHeld } else { AddressChange::Unknown })
    }
}

impl RelationService {
    async fn changed(&self, id: RelationId) -> Result<AddressChange, StoreError> {
        // The id only: an address is Personal Data.
        tracing::debug!(relation = %id, "changed the mail addresses of a relation");
        Ok(self
            .list()
            .await?
            .into_iter()
            .find(|listing| listing.relation.id == id)
            .map_or(AddressChange::Unknown, AddressChange::Changed))
    }
}
