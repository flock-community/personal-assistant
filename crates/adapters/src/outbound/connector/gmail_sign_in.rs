use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use pa_application::feature::SecretSource;
use pa_application::port::outbound::{
    ConnectorError, ConnectorSignIn, ExtensionStorage, SignInState, StoreError,
};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::task::JoinHandle;

use super::GmailConnector;
use super::process::{Output, spawn};

const CLIENT_ID: &str = "GMAIL_CLIENT_ID";
const CLIENT_SECRET: &str = "GMAIL_CLIENT_SECRET";
const REFRESH_TOKEN: &str = "GMAIL_REFRESH_TOKEN";
const NAMES: [&str; 3] = [CLIENT_ID, CLIENT_SECRET, REFRESH_TOKEN];
const START_TIMEOUT: Duration = Duration::from_secs(10);

/// The credentials Gmail runs with. A client id and its secret come from one place, and a token only goes with the
/// client it was given for: the environment's client wins over a stored one, and a token in the environment without a
/// client there is not used.
#[derive(Default)]
pub struct GmailCredentials {
    client: Option<(SecretSource, String, String)>,
    token: Option<(SecretSource, String)>,
}

impl GmailCredentials {
    pub fn resolve(
        environment: impl Fn(&str) -> Option<String>,
        storage: &ExtensionStorage,
    ) -> Result<Self, StoreError> {
        let stored_client = storage.get(CLIENT_ID)?.zip(storage.get(CLIENT_SECRET)?);
        let stored_token = storage.get(REFRESH_TOKEN)?.map(|token| (SecretSource::Stored, token));
        Ok(match (environment(CLIENT_ID).zip(environment(CLIENT_SECRET)), stored_client) {
            (Some((id, secret)), stored) => Self {
                client: Some((SecretSource::Environment, id, secret)),
                token: environment(REFRESH_TOKEN)
                    .map(|token| (SecretSource::Environment, token))
                    .or(stored_token.filter(|_| stored.is_none())),
            },
            (None, Some((id, secret))) => {
                Self { client: Some((SecretSource::Stored, id, secret)), token: stored_token }
            }
            (None, None) => Self::default(),
        })
    }

    /// Under the names of the environment variables of the Connector.
    pub fn variables(&self) -> HashMap<String, String> {
        let mut variables = HashMap::new();
        if let Some((_, id, secret)) = &self.client {
            variables.insert(CLIENT_ID.into(), id.clone());
            variables.insert(CLIENT_SECRET.into(), secret.clone());
        }
        if let Some((_, token)) = &self.token {
            variables.insert(REFRESH_TOKEN.into(), token.clone());
        }
        variables
    }
}

#[derive(Default)]
struct Progress {
    waiting: Option<String>,
    problem: Option<String>,
}

/// The sign-in to Gmail (ADR 0088): the Connector program runs the OAuth consent flow and reaches Google; this adapter
/// keeps the client and the token in the Feature's own storage, under the names of the environment variables, and gives
/// a new token to the running Connector.
pub struct GmailSignIn {
    program: String,
    environment: HashMap<String, String>,
    storage: ExtensionStorage,
    connector: Option<Arc<GmailConnector>>,
    progress: Arc<Mutex<Progress>>,
    attempt: tokio::sync::Mutex<Option<JoinHandle<()>>>,
}

impl GmailSignIn {
    /// `connector` is None while Gmail does not run: a token is then used from the next start of the backend.
    pub fn new(
        program: String,
        environment: HashMap<String, String>,
        storage: ExtensionStorage,
        connector: Option<Arc<GmailConnector>>,
    ) -> Self {
        Self {
            program,
            environment,
            storage,
            connector,
            progress: Arc::default(),
            attempt: tokio::sync::Mutex::new(None),
        }
    }

    fn credentials(&self) -> Result<GmailCredentials, StoreError> {
        GmailCredentials::resolve(|name| self.environment.get(name).cloned(), &self.storage)
    }

    /// Ends the sign-in that waits, if any, and returns only when it can no longer store a token.
    async fn end(&self, attempt: &mut Option<JoinHandle<()>>) {
        if let Some(task) = attempt.take() {
            task.abort();
            let _ = task.await;
        }
        *self.progress.lock().expect("the lock is not poisoned") = Progress::default();
    }

    /// The base of the environment, with `credentials` in the place of its own.
    fn environment_with(&self, credentials: &GmailCredentials) -> HashMap<String, String> {
        let mut environment = self.environment.clone();
        for name in NAMES {
            environment.remove(name);
        }
        environment.extend(credentials.variables());
        environment
    }

    fn remove_stored(&self) -> Result<(), StoreError> {
        for name in NAMES {
            self.storage.remove(name)?;
        }
        if let Some(connector) = &self.connector {
            connector.use_environment(self.environment_with(&self.credentials()?));
        }
        Ok(())
    }
}

/// The client id and secret of the `client_secret.json` Google gives for a "Desktop app" client.
fn desktop_client(file: &str) -> Result<(String, String), String> {
    let json: Value = serde_json::from_str(file)
        .map_err(|_| "paste the whole content of the JSON file you downloaded from Google")?;
    if json.get("web").is_some() {
        return Err("this is a client of type \"Web application\"; create one of type \"Desktop app\"".into());
    }
    let value = |name: &str| {
        json["installed"][name].as_str().filter(|value| !value.trim().is_empty()).map(str::to_string)
    };
    value("client_id")
        .zip(value("client_secret"))
        .ok_or_else(|| "this file holds no client id and secret of a \"Desktop app\" client".into())
}

async fn next_message(output: &mut Output) -> Option<Value> {
    serde_json::from_str(&output.next_line().await.ok()??).ok()
}

#[async_trait]
impl ConnectorSignIn for GmailSignIn {
    fn state(&self) -> Result<SignInState, StoreError> {
        let credentials = self.credentials()?;
        let progress = self.progress.lock().expect("the lock is not poisoned");
        Ok(SignInState {
            client: credentials.client.map(|(source, ..)| source),
            token: credentials.token.map(|(source, _)| source),
            waiting: progress.waiting.clone(),
            problem: progress.problem.clone(),
            refused: self.connector.as_ref().is_some_and(|connector| connector.sign_in_refused()),
        })
    }

    async fn set_client(&self, file: &str) -> Result<Result<(), String>, StoreError> {
        let (id, secret) = match desktop_client(file) {
            Ok(client) => client,
            Err(why) => return Ok(Err(why)),
        };
        let mut attempt = self.attempt.lock().await;
        self.end(&mut attempt).await;
        self.remove_stored()?;
        self.storage.set(CLIENT_ID, &id)?;
        self.storage.set(CLIENT_SECRET, &secret)?;
        Ok(Ok(()))
    }

    async fn start(&self) -> Result<(), ConnectorError> {
        let mut attempt = self.attempt.lock().await;
        self.end(&mut attempt).await;
        let unreadable = |_| ConnectorError("The stored Google client could not be read".into());
        let credentials = self.credentials().map_err(unreadable)?;
        let own_client = matches!(credentials.client, Some((SecretSource::Stored, ..)));
        let mut environment = self.environment_with(&GmailCredentials { token: None, ..credentials });
        let mut child = spawn(&self.program, &["consent".into()], &environment)?;
        let stdout = child.stdout.take().ok_or_else(|| ConnectorError("The sign-in did not start".into()))?;
        let mut output = BufReader::new(stdout).lines();
        let url = tokio::time::timeout(START_TIMEOUT, next_message(&mut output))
            .await
            .ok()
            .flatten()
            .and_then(|message| message["url"].as_str().map(str::to_string))
            .ok_or_else(|| ConnectorError("The sign-in did not start".into()))?;
        self.progress.lock().expect("the lock is not poisoned").waiting = Some(url);

        let (progress, storage, connector) =
            (self.progress.clone(), self.storage.clone(), self.connector.clone());
        *attempt = Some(tokio::spawn(async move {
            // Dropped with this task, which stops the program.
            let _child = child;
            let answer = next_message(&mut output).await.unwrap_or_default();
            // No await from here on, so ending this task cannot leave a stored token the Connector does not have.
            let store = |token: &str| {
                if !own_client {
                    // The token is for the environment's client, not for one stored before.
                    storage.remove(CLIENT_ID)?;
                    storage.remove(CLIENT_SECRET)?;
                }
                storage.set(REFRESH_TOKEN, token)
            };
            let problem = match answer["refresh_token"].as_str() {
                Some(token) if store(token).is_ok() => {
                    if let Some(connector) = connector {
                        environment.insert(REFRESH_TOKEN.into(), token.into());
                        connector.use_environment(environment);
                    }
                    None
                }
                Some(_) => Some("the token could not be stored".to_string()),
                None => Some(answer["error"].as_str().unwrap_or("the sign-in stopped").to_string()),
            };
            *progress.lock().expect("the lock is not poisoned") = Progress { waiting: None, problem };
        }));
        Ok(())
    }

    async fn forget(&self) -> Result<(), StoreError> {
        let mut attempt = self.attempt.lock().await;
        self.end(&mut attempt).await;
        self.remove_stored()
    }
}

#[cfg(test)]
mod tests {
    use pa_application::port::outbound::ExtensionStore;
    use pa_application::testing::InMemoryStore;

    use super::*;

    fn resolved(environment: &[&str], stored: &[&str]) -> Vec<String> {
        let store: Arc<dyn ExtensionStore> = Arc::new(InMemoryStore::default());
        let storage = ExtensionStorage::new(store, "gmail");
        for name in stored {
            storage.set(name, "stored").unwrap();
        }
        let variable = |name: &str| environment.contains(&name).then(|| "environment".to_string());
        let variables = GmailCredentials::resolve(variable, &storage).unwrap().variables();
        NAMES.iter().map(|name| variables.get(*name).cloned().unwrap_or_default()).collect()
    }

    #[test]
    fn a_client_comes_whole_from_one_place_and_a_token_only_with_the_client_it_was_given_for() {
        let client = [CLIENT_ID, CLIENT_SECRET];
        assert_eq!(resolved(&NAMES, &NAMES), ["environment"; 3]);
        assert_eq!(resolved(&client, &[REFRESH_TOKEN]), ["environment", "environment", "stored"]);
        assert_eq!(resolved(&client, &NAMES), ["environment", "environment", ""]);
        assert_eq!(resolved(&[CLIENT_ID], &NAMES), ["stored"; 3]);
        assert_eq!(resolved(&[REFRESH_TOKEN], &client), ["stored", "stored", ""]);
        assert_eq!(resolved(&[REFRESH_TOKEN], &[]), [""; 3]);
    }
}
