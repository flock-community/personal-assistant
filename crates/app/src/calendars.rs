//! The calendars the user adds to the ICS Extension by address (ADR 0076), on the Features page.

use std::sync::Arc;

use async_trait::async_trait;
use pa_adapters::outbound::calendar::{IcsEntry, check_address, entries, save_entries};
use pa_application::port::inbound::{CalendarAddresses, CalendarRefusal};
use pa_application::port::outbound::{ExtensionStorage, StoreError};
use pa_application::service::CalendarSync;

pub struct IcsAddresses {
    storage: ExtensionStorage,
    sync: Arc<CalendarSync>,
}

impl IcsAddresses {
    pub fn new(storage: ExtensionStorage, sync: Arc<CalendarSync>) -> Self {
        Self { storage, sync }
    }
}

#[async_trait]
impl CalendarAddresses for IcsAddresses {
    fn list(&self) -> Result<Vec<(String, String)>, StoreError> {
        Ok(entries(&self.storage)?.into_iter().map(|entry| (entry.id, entry.name)).collect())
    }

    async fn add(&self, name: &str, address: &str) -> Result<(String, String), CalendarRefusal> {
        let name = name.trim();
        if name.is_empty() {
            return Err(CalendarRefusal::Invalid("name".into()));
        }
        // The refusal names the field, never the address.
        check_address(address).map_err(|_| CalendarRefusal::Invalid("address".into()))?;
        let mut stored = entries(&self.storage)?;
        let entry = IcsEntry {
            id: uuid::Uuid::new_v4().to_string(),
            name: name.into(),
            address: address.trim().into(),
        };
        stored.push(entry.clone());
        save_entries(&self.storage, &stored)?;
        self.sync.run().await;
        Ok((entry.id, entry.name))
    }

    async fn remove(&self, id: &str) -> Result<(String, String), CalendarRefusal> {
        let mut stored = entries(&self.storage)?;
        let at = stored.iter().position(|entry| entry.id == id).ok_or(CalendarRefusal::NotFound)?;
        let removed = stored.remove(at);
        save_entries(&self.storage, &stored)?;
        self.sync.run().await;
        Ok((removed.id, removed.name))
    }
}
