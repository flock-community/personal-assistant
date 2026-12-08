//! A Transactions Extension as a Feature (ADR 0069, ADR 0078): the key, the switch, the accounts kept and the interval of
//! its Sync. Every bank the build ships gets one, and they are all the same: every text is written from the name the
//! Extension gives, and nothing here names a bank.

use std::collections::BTreeSet;
use std::sync::Arc;

use async_trait::async_trait;
use pa_domain::money::BankSyncSettings;

use super::{
    Action, ActionPlace, Applies, Feature, FeatureDescription, FeatureDetail, FeatureGroup, FeatureState,
    Field, FieldInput, FieldKind, FieldOption, Media, Outcome, Reach, Refusal, SecretSource, Stage,
};
use crate::port::outbound::{StoreError, TOKEN_KEY};
use crate::service::MoneySync;

const ACCOUNTS: &str = "accounts";
const INTERVAL: &str = "interval";
const READ_ACCOUNTS: &str = "read-accounts";
const SYNC_NOW: &str = "sync";
const FORGET: &str = "forget";

pub struct BankSyncFeature {
    sync: Arc<MoneySync>,
    description: FeatureDescription,
}

impl BankSyncFeature {
    pub fn new(sync: Arc<MoneySync>, icon: Option<Media>) -> Self {
        let extension = sync.description().clone();
        let name = &extension.name;
        let description = FeatureDescription {
            id: format!("{}-money", extension.id),
            name: format!("{name} accounts"),
            summary: format!(
                "Keeps the payments of the {name} accounts you choose up to date, for questions about money."
            ),
            group: FeatureGroup::Connectors,
            overview: format!(
                "The payments of the {name} accounts you choose are kept in the assistant's database, next to the \
                 accounts you fill from files. A Sync reads what is new at {name} every few minutes; the first one \
                 reads the last year.\n\n\
                 It needs an API key from {name}. The key is kept in the assistant's database and never shown again. \
                 A key from {name} may allow more than reading; this Extension has no way to use that: it can only \
                 read.\n\n\
                 The model never reads {name} itself: it reads the payments kept here."
            ),
            surfaces: vec![format!("The {name} accounts you keep, with their payments and balances")],
            requires: Vec::new(),
            reach: vec![
                Reach::new(
                    "Reads",
                    format!(
                        "Your {name} accounts and their balances, and the payments of the accounts you choose, on every \
                         Sync."
                    ),
                ),
                Reach::new("Changes", format!("Nothing at {name}. It cannot make a payment or move money.")),
                Reach::new("Sends", format!("Your key, to {name} only. Nothing from your conversations.")),
            ],
            crosses: true,
            applies: Applies::Live,
            icon,
            screenshots: Vec::new(),
        };
        Self { sync, description }
    }

    fn name(&self) -> &str {
        &self.sync.description().name
    }

    fn turn_off_first(&self, what: &str) -> Refusal {
        Refusal::Conflict {
            code: "connected".into(),
            reason: format!(
                "Turn {} off before you {what}: another key can be another account.",
                self.description.name
            ),
        }
    }
}

fn amount(cents: i64, currency: &str) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    format!("{sign}{}.{:02} {currency}", cents.unsigned_abs() / 100, cents.unsigned_abs() % 100)
}

#[async_trait]
impl Feature for BankSyncFeature {
    fn description(&self) -> &FeatureDescription {
        &self.description
    }

    async fn detail(&self) -> Result<FeatureDetail, StoreError> {
        let settings = self.sync.settings()?;
        let token = self.sync.token_stored()?;
        let kept = self.sync.kept()?;
        let listed = self.sync.listed();
        let mut state = FeatureState::new(if token { Stage::Ready } else { Stage::NotSetUp }, settings.on);
        state.confirmed = settings.confirmed;
        if let Some(last) = self.sync.last() {
            state.status_at = Some(last.at);
            match last.outcome {
                Ok(report) => {
                    state.status = Some(format!(
                        "Last Sync: {} new payments in {} accounts.",
                        report.added, report.accounts
                    ))
                }
                Err(problem) => state.problem = Some(problem),
            }
        }
        let held: Vec<String> = kept.iter().filter_map(|a| a.external_id.clone()).collect();
        let options: Vec<FieldOption> = match &listed {
            Some(accounts) => accounts
                .iter()
                .map(|a| {
                    let mut option = FieldOption::new(a.id.clone(), a.name.clone());
                    if let Some(cents) = a.balance_cents {
                        option = option.meta(amount(cents, &a.currency));
                    }
                    if !a.active {
                        option = option.note("Closed: it cannot be kept.");
                    }
                    option
                })
                .collect(),
            None => kept
                .iter()
                .map(|a| FieldOption::new(a.external_id.clone().unwrap_or_default(), a.name.clone()))
                .collect(),
        };
        let mut accounts =
            Field::new(ACCOUNTS, "Accounts to keep", FieldKind::Multi).values(held).options(options);
        if listed.is_none() {
            accounts = accounts.note(format!("Read the accounts from {} to choose.", self.name()));
        }
        let fields = vec![
            Field::new(TOKEN_KEY, "API key", FieldKind::Secret(token.then_some(SecretSource::Stored)))
                .locked(
                    settings.on.then(|| format!("Turn {} off to replace the key.", self.description.name)),
                ),
            accounts,
            Field::new(
                INTERVAL,
                "Sync every",
                FieldKind::Number {
                    min: i64::from(*BankSyncSettings::INTERVAL_RANGE.start()),
                    max: i64::from(*BankSyncSettings::INTERVAL_RANGE.end()),
                    unit: Some("minutes".into()),
                },
            )
            .value(settings.interval_minutes.to_string()),
        ];
        let mut read =
            Action::new(READ_ACCOUNTS, format!("Read accounts from {}", self.name()), ActionPlace::Settings)
                .enabled(token);
        if token && listed.is_none() {
            read = read.primary();
        }
        let actions = vec![
            read,
            Action::new(SYNC_NOW, "Sync now", ActionPlace::Settings)
                .enabled(settings.on && token && !kept.is_empty()),
            Action::new(FORGET, "Forget setup", ActionPlace::Remove)
                .note("Removes the key and what the Extension keeps for it. The payments stay.")
                .enabled(!settings.on)
                .confirm(format!("Forget the {} key?", self.name())),
        ];
        Ok(FeatureDetail { state, fields, actions })
    }

    async fn switch(&self, on: bool) -> Result<Outcome, StoreError> {
        let mut settings = self.sync.settings()?;
        settings.on = on;
        if on {
            settings.confirmed = true;
        }
        self.sync.save_settings(&settings)?;
        Ok(Ok(()))
    }

    async fn save(&self, inputs: &[FieldInput]) -> Result<Outcome, StoreError> {
        let mut settings = self.sync.settings()?;
        let mut chosen: Option<BTreeSet<String>> = None;
        for input in inputs {
            match input.key.as_str() {
                INTERVAL => {
                    let minutes = input.value.as_deref().and_then(|v| v.trim().parse::<u32>().ok());
                    match minutes.filter(|m| BankSyncSettings::INTERVAL_RANGE.contains(m)) {
                        Some(minutes) => settings.interval_minutes = minutes,
                        None => {
                            let range = BankSyncSettings::INTERVAL_RANGE;
                            return Ok(Err(Refusal::Invalid {
                                key: INTERVAL.into(),
                                reason: format!(
                                    "A whole number of minutes from {} to {}.",
                                    range.start(),
                                    range.end()
                                ),
                            }));
                        }
                    }
                }
                ACCOUNTS => chosen = Some(input.values.clone().unwrap_or_default().into_iter().collect()),
                other => return Ok(Err(Refusal::UnknownField(other.into()))),
            }
        }
        if let Some(chosen) = chosen {
            let held: BTreeSet<String> =
                self.sync.kept()?.into_iter().filter_map(|a| a.external_id).collect();
            let added: Vec<String> = chosen.difference(&held).cloned().collect();
            if !added.is_empty() {
                let listed = self.sync.listed().unwrap_or_default();
                if let Some(id) = added.iter().find(|id| !listed.iter().any(|a| &a.id == *id && a.active)) {
                    return Ok(Err(Refusal::Invalid {
                        key: ACCOUNTS.into(),
                        reason: format!("{id} is not an open account that {} listed.", self.name()),
                    }));
                }
                match self.sync.keep(&added).await {
                    Ok(report) if !report.taken.is_empty() => {
                        return Ok(Err(Refusal::Invalid {
                            key: ACCOUNTS.into(),
                            reason: "Another account here has that IBAN. An account takes its payments from one place: \
                                     remove the other one first."
                                .into(),
                        }));
                    }
                    Ok(_) => {}
                    Err(crate::service::MoneySyncFailure::Store(e)) => return Err(e),
                    Err(crate::service::MoneySyncFailure::Extension(_)) => {
                        return Ok(Err(Refusal::Conflict {
                            code: "not-read".into(),
                            reason: format!("{} could not be read. Nothing was kept.", self.name()),
                        }));
                    }
                }
            }
            let removed: Vec<String> = held.difference(&chosen).cloned().collect();
            self.sync.release(&removed)?;
        }
        self.sync.save_settings(&settings)?;
        Ok(Ok(()))
    }

    async fn set_secret(&self, key: &str, value: &str) -> Result<Outcome, StoreError> {
        if key != TOKEN_KEY {
            return Ok(Err(Refusal::UnknownField(key.into())));
        }
        if value.trim().is_empty() {
            return Ok(Err(Refusal::Invalid { key: key.into(), reason: "The key is empty.".into() }));
        }
        if self.sync.settings()?.on {
            return Ok(Err(self.turn_off_first("replace the key")));
        }
        self.sync.set_token(Some(value))?;
        Ok(Ok(()))
    }

    async fn remove_secret(&self, key: &str) -> Result<Outcome, StoreError> {
        if key != TOKEN_KEY {
            return Ok(Err(Refusal::UnknownField(key.into())));
        }
        if self.sync.settings()?.on {
            return Ok(Err(self.turn_off_first("remove the key")));
        }
        self.sync.set_token(None)?;
        Ok(Ok(()))
    }

    async fn act(&self, action: &str, _argument: Option<&str>) -> Result<Outcome, StoreError> {
        match action {
            READ_ACCOUNTS => Ok(match self.sync.remote_accounts().await {
                Ok(_) => Ok(()),
                Err(error) if error.is_credentials_refused() => {
                    Err(Refusal::NotReady(format!("{} refused the key.", self.name())))
                }
                Err(_) => Err(Refusal::Conflict {
                    code: "not-read".into(),
                    reason: format!("{} could not be read.", self.name()),
                }),
            }),
            SYNC_NOW => {
                if !self.sync.settings()?.on {
                    return Ok(Err(Refusal::NotReady(format!("Turn {} on first.", self.description.name))));
                }
                // How it went shows as the status or the problem.
                let _recorded = self.sync.run_and_record().await;
                Ok(Ok(()))
            }
            FORGET => {
                if self.sync.settings()?.on {
                    return Ok(Err(self.turn_off_first("forget the key")));
                }
                self.sync.set_token(None)?;
                Ok(Ok(()))
            }
            _ => Ok(Err(Refusal::UnknownAction)),
        }
    }
}
