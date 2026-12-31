//! The mail accounts next to the Feature Gmail as a Feature (ADR 0069, ADR 0096, ADR 0101). The user adds and removes them on the
//! page. A new one is used from the next start; the switch and a removal apply at once.

use std::sync::Arc;

use async_trait::async_trait;
use pa_application::feature::{
    Action, ActionPlace, Applies, Feature, FeatureDescription, FeatureDetail, FeatureGroup, FeatureState,
    Field, FieldInput, FieldKind, Media, Outcome, Reach, Refusal, Stage,
};
use pa_application::port::outbound::{AddedMailAccount, MailAccountSetup, MailAccountUse, StoreError};

pub const ID: &str = "mail-accounts";

const NAME: &str = "name";
const ADDRESS: &str = "address";
const SERVER: &str = "server";
const PASSWORD: &str = "password";
const ADD: &str = "Add an account";

/// `encrypted`: the database that keeps the passwords is.
pub struct MailAccountsFeature {
    description: FeatureDescription,
    setup: Arc<dyn MailAccountSetup>,
    encrypted: bool,
}

impl MailAccountsFeature {
    pub fn new(setup: Arc<dyn MailAccountSetup>, encrypted: bool) -> Self {
        Self { description: description(), setup, encrypted }
    }
}

fn description() -> FeatureDescription {
    FeatureDescription {
        id: ID.into(),
        name: "Other mail accounts".into(),
        summary: "More mail accounts, over IMAP: a second Gmail account, Fastmail, iCloud, GMX and others."
            .into(),
        group: FeatureGroup::Connectors,
        overview: include_str!("mail_accounts/overview.md").into(),
        surfaces: vec![
            "The Mail tab, with a switch between the accounts".into(),
            "Mail lookups in a conversation, each after an Approval for that account".into(),
            "Archive and Report spam in the Mail tab, each after an Approval for that account".into(),
        ],
        requires: Vec::new(),
        reach: vec![
            Reach::new(
                "Reads",
                "Each account you add, at its own server: its folders, what you search for, and a mail you open or the \
                 assistant looks up.",
            ),
            Reach::new(
                "Changes",
                "Archive and spam of a mail, only by a button in the Mail tab and each with your Approval, where the \
                 server has the folder for it. It cannot send or delete a mail.",
            ),
            Reach::new(
                "Access",
                "A mail password often gives full access: whoever has it can read, send and delete all mail of the \
                 account. The assistant has no tool to send or delete.",
            ),
            Reach::new(
                "Does not do",
                "No background reading: the Mail assist prefetch, the Mail Inbox Run, Latest developments and scheduled \
                 tasks that wait for a mail read only the account under the Feature Gmail. No labels. No sender check: a sender always shows as not \
                 confirmed.",
            ),
        ],
        crosses: true,
        applies: Applies::Live,
        icon: Some(Media {
            name: "icon.svg",
            content_type: "image/svg+xml",
            bytes: include_bytes!("mail_accounts/icon.svg"),
            caption: "",
        }),
        screenshots: Vec::new(),
    }
}

fn state(on: bool, accounts: &[AddedMailAccount]) -> FeatureState {
    let names = |now: MailAccountUse| {
        let names: Vec<&str> = accounts
            .iter()
            .filter(|account| account.now == now)
            .map(|account| account.name.as_str())
            .collect();
        (!names.is_empty()).then(|| names.join(", "))
    };
    let mut state = FeatureState::new(if accounts.is_empty() { Stage::NotSetUp } else { Stage::Ready }, on);
    if accounts.is_empty() {
        state.status =
            Some("Add an account under Settings. The Overview says how for the common services.".into());
    } else if let Some(names) = names(MailAccountUse::AtNextStart).filter(|_| on) {
        state.waits_for_restart = true;
        state.status = Some(format!("Restart the backend to use {names}."));
    }
    let half_removed = names(MailAccountUse::HalfRemoved)
        .map(|names| format!("The removal of {names} did not finish. It no longer works; remove it again."));
    let refused = names(MailAccountUse::PasswordRefused).map(|names| {
        format!("The mail server no longer takes the password of {names}. Enter the new one under Settings.")
    });
    let problems: Vec<String> = half_removed.into_iter().chain(refused).collect();
    state.problem = (!problems.is_empty()).then(|| problems.join(" "));
    state
}

fn fields(accounts: &[AddedMailAccount], encrypted: bool) -> Vec<Field> {
    let mut fields: Vec<Field> = accounts
        .iter()
        .map(|account| {
            let note = match account.now {
                MailAccountUse::InUse => format!("At {}.", account.server),
                MailAccountUse::AtNextStart => {
                    format!("At {}. Used from the next start of the backend.", account.server)
                }
                MailAccountUse::PasswordRefused => format!(
                    "At {}. The server no longer takes its password. Enter the new one below, with this name, address \
                     and server.",
                    account.server
                ),
                MailAccountUse::HalfRemoved => "Its removal did not finish. Remove it again.".into(),
            };
            Field::new(&format!("account-{}", account.name), "Address", FieldKind::Fixed)
                .value(&account.address)
                .note(note)
                .section(&account.name)
        })
        .collect();
    let entry = |key: &str, label: &str, kind: FieldKind, note: &str| {
        Field::new(key, label, kind).note(note).section(ADD)
    };
    let kept =
        if encrypted { "" } else { " The database is not encrypted, so it is kept there as plain text." };
    fields.extend([
        entry(
            NAME,
            "Short name",
            FieldKind::Text,
            "1 to 12 lowercase letters or digits, such as work. It is what the Mail tab shows. To replace the password of \
             an account you have, enter its name, address and server again with the new password.",
        ),
        entry(ADDRESS, "Mail address", FieldKind::Text, "The address you sign in with at the service."),
        entry(
            SERVER,
            "IMAP server",
            FieldKind::Text,
            "Such as imap.fastmail.com. The Overview lists the servers of the common services.",
        ),
        entry(
            PASSWORD,
            "Password",
            FieldKind::Password,
            &format!(
                "An app password if the service has them. Save tries it at the server, which can take half a minute, and \
                 keeps nothing when it is refused. A mail password often gives full access: whoever has it can read, \
                 send and delete all your mail.{kept}"
            ),
        ),
    ]);
    fields
}

fn actions(accounts: &[AddedMailAccount]) -> Vec<Action> {
    accounts
        .iter()
        .map(|AddedMailAccount { name, address, .. }| {
            Action::new("remove", format!("Remove {name}"), ActionPlace::Settings)
                .argument(name)
                .section(name)
                .confirm(format!(
                    "Remove the mail account {name} ({address})? It stops at once. Its password is deleted here and your \
                     Approvals for it are taken back. The summaries, checks and draft replies made for its \
                     mail are deleted too, so copy a draft you still need first. Conversations and Disclosures stay, and \
                     so does your mail at the service. The name {name} is not used again."
                ))
        })
        .collect()
}

#[async_trait]
impl Feature for MailAccountsFeature {
    fn description(&self) -> &FeatureDescription {
        &self.description
    }

    async fn detail(&self) -> Result<FeatureDetail, StoreError> {
        let on = self.setup.on()?;
        // The page lists every Feature, so accounts that cannot be read must not fail it.
        let Ok(accounts) = self.setup.accounts() else {
            let mut state = FeatureState::new(Stage::NotSetUp, on);
            state.problem = Some("The stored mail accounts could not be read, so none is in use.".into());
            return Ok(FeatureDetail { state, fields: Vec::new(), actions: Vec::new() });
        };
        Ok(FeatureDetail {
            state: state(on, &accounts),
            fields: fields(&accounts, self.encrypted),
            actions: actions(&accounts),
        })
    }

    async fn switch(&self, on: bool) -> Result<Outcome, StoreError> {
        self.setup.switch(on).await.map(Ok)
    }

    /// Adds one account, or replaces the password of one.
    async fn save(&self, inputs: &[FieldInput]) -> Result<Outcome, StoreError> {
        if let Some(other) =
            inputs.iter().find(|i| ![NAME, ADDRESS, SERVER, PASSWORD].contains(&i.key.as_str()))
        {
            return Ok(Err(Refusal::UnknownField(other.key.clone())));
        }
        let entered = |key: &str| {
            inputs
                .iter()
                .find(|input| input.key == key)
                .and_then(|input| input.value.as_deref())
                .unwrap_or_default()
        };
        self.setup.add(entered(NAME), entered(ADDRESS), entered(SERVER), entered(PASSWORD)).await
    }

    async fn set_secret(&self, key: &str, _: &str) -> Result<Outcome, StoreError> {
        Ok(Err(Refusal::UnknownField(key.into())))
    }

    async fn remove_secret(&self, key: &str) -> Result<Outcome, StoreError> {
        Ok(Err(Refusal::UnknownField(key.into())))
    }

    async fn act(&self, action: &str, argument: Option<&str>) -> Result<Outcome, StoreError> {
        match (action, argument) {
            ("remove", Some(name)) => self.setup.remove(name).await.map(Ok),
            _ => Ok(Err(Refusal::UnknownAction)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(name: &str, now: MailAccountUse) -> AddedMailAccount {
        AddedMailAccount {
            name: name.into(),
            address: format!("me@{name}.example"),
            server: "imap.example.org".into(),
            now,
        }
    }

    #[test]
    fn the_reach_and_the_overview_say_what_the_assistant_does_not_do_for_these_accounts() {
        let description = description();
        let reach: String = description.reach.iter().map(|reach| reach.text.as_str()).collect();
        for text in [&reach, &description.overview] {
            for limit in [
                "prefetch",
                "Mail Inbox Run",
                "Latest developments",
                "scheduled tasks",
                "abels",
                "ender check",
            ] {
                assert!(text.contains(limit), "{limit}");
            }
        }
        assert!(reach.contains("full access"));
        for text in [&reach, &description.overview] {
            for act in ["rchive", "spam", "earch", "Approval", "cannot send or delete"] {
                assert!(text.contains(act), "{act}");
            }
        }
        assert!(description.surfaces.iter().any(|surface| surface.contains("Archive")));
        assert!(description.overview.contains("`imap.gmail.com`"));
        assert!(description.overview.contains("before the @"));
    }

    #[test]
    fn each_account_has_its_own_part_with_its_address_and_its_removal() {
        let accounts = [account("work", MailAccountUse::InUse), account("home", MailAccountUse::AtNextStart)];
        let fields = fields(&accounts, true);
        assert_eq!(fields[1].section.as_deref(), Some("home"));
        assert_eq!(fields[1].value.as_deref(), Some("me@home.example"));
        assert!(fields[1].note.as_deref().unwrap().contains("next start"));
        assert!(!fields.last().unwrap().note.as_deref().unwrap().contains("not encrypted"));
        let actions = actions(&accounts);
        assert_eq!(
            (actions[1].argument.as_deref(), actions[1].section.as_deref()),
            (Some("home"), Some("home"))
        );
        assert!(actions[1].confirm.as_deref().unwrap().contains("draft replies"));
    }

    #[test]
    fn a_password_the_server_refused_is_a_problem_that_says_how_to_replace_it() {
        let accounts =
            [account("work", MailAccountUse::PasswordRefused), account("home", MailAccountUse::HalfRemoved)];
        let problem = state(true, &accounts).problem.unwrap();
        assert!(problem.contains("password of work") && problem.contains("removal of home"), "{problem}");
        let note = fields(&accounts, true)[0].note.clone().unwrap();
        assert!(note.contains("imap.example.org") && note.contains("no longer takes"), "{note}");
    }

    #[test]
    fn a_new_account_waits_for_a_restart_and_a_removal_that_failed_is_a_problem() {
        let accounts =
            [account("work", MailAccountUse::HalfRemoved), account("home", MailAccountUse::AtNextStart)];
        let shown = state(true, &accounts);
        assert!(shown.waits_for_restart);
        assert_eq!(shown.status.as_deref(), Some("Restart the backend to use home."));
        assert!(shown.problem.unwrap().contains("work did not finish"));
        assert!(!state(false, &accounts).waits_for_restart);
        assert_eq!(state(true, &[]).stage, Stage::NotSetUp);
    }
}
