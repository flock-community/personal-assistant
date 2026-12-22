use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use pa_application::feature::SecretSource;
use pa_application::port::outbound::{
    ConnectorError, ConnectorSignIn, ExtensionStorage, SignInState, StoreError,
};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, BufReader, Lines};
use tokio::process::ChildStdout;
use tokio::task::JoinHandle;

use super::GmailConnector;
use super::process::spawn;

const CLIENT_ID: &str = "GMAIL_CLIENT_ID";
const CLIENT_SECRET: &str = "GMAIL_CLIENT_SECRET";
const REFRESH_TOKEN: &str = "GMAIL_REFRESH_TOKEN";
const START_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Default)]
struct Progress {
    waiting: Option<String>,
    problem: Option<String>,
}

/// The sign-in to Gmail (ADR 0088): the Connector program runs the OAuth consent flow and reaches Google; this adapter
/// keeps the client and the token in the Feature's own storage, under the names of the environment variables, and gives
/// a new token to the running Connector. A credential in `environment` wins over a stored one.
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

    fn source(&self, name: &str) -> Result<Option<SecretSource>, StoreError> {
        if self.environment.contains_key(name) {
            return Ok(Some(SecretSource::Environment));
        }
        Ok(self.storage.get(name)?.map(|_| SecretSource::Stored))
    }

    /// Ends the sign-in that waits, if any, and returns only when it can no longer store a token.
    async fn end(&self, attempt: &mut Option<JoinHandle<()>>) {
        if let Some(task) = attempt.take() {
            task.abort();
            let _ = task.await;
        }
        *self.progress.lock().expect("the lock is not poisoned") = Progress::default();
    }

    fn with_stored(&self) -> Result<HashMap<String, String>, StoreError> {
        let mut environment = self.environment.clone();
        for name in [CLIENT_ID, CLIENT_SECRET, REFRESH_TOKEN] {
            if !environment.contains_key(name)
                && let Some(value) = self.storage.get(name)?
            {
                environment.insert(name.into(), value);
            }
        }
        Ok(environment)
    }

    async fn remove_stored(&self) -> Result<(), StoreError> {
        for name in [CLIENT_ID, CLIENT_SECRET, REFRESH_TOKEN] {
            self.storage.remove(name)?;
        }
        if let Some(connector) = &self.connector {
            connector.restart_with(self.with_stored()?).await;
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

type Output = Lines<BufReader<ChildStdout>>;

async fn next_message(output: &mut Output) -> Option<Value> {
    serde_json::from_str(&output.next_line().await.ok()??).ok()
}

#[async_trait]
impl ConnectorSignIn for GmailSignIn {
    fn state(&self) -> Result<SignInState, StoreError> {
        let progress = self.progress.lock().expect("the lock is not poisoned");
        Ok(SignInState {
            client: self.source(CLIENT_ID)?.and(self.source(CLIENT_SECRET)?),
            token: self.source(REFRESH_TOKEN)?,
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
        self.remove_stored().await?;
        self.storage.set(CLIENT_ID, &id)?;
        self.storage.set(CLIENT_SECRET, &secret)?;
        Ok(Ok(()))
    }

    async fn start(&self) -> Result<(), ConnectorError> {
        let mut attempt = self.attempt.lock().await;
        self.end(&mut attempt).await;
        let unreadable = |_| ConnectorError("The stored Google client could not be read".into());
        let mut environment = self.with_stored().map_err(unreadable)?;
        environment.remove(REFRESH_TOKEN);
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
            let problem = match answer["refresh_token"].as_str() {
                Some(token) => match storage.set(REFRESH_TOKEN, token) {
                    Ok(()) => {
                        if let Some(connector) = connector {
                            environment.insert(REFRESH_TOKEN.into(), token.into());
                            connector.restart_with(environment).await;
                        }
                        None
                    }
                    Err(_) => Some("the token could not be stored".to_string()),
                },
                None => Some(answer["error"].as_str().unwrap_or("the sign-in stopped").to_string()),
            };
            *progress.lock().expect("the lock is not poisoned") = Progress { waiting: None, problem };
        }));
        Ok(())
    }

    async fn forget(&self) -> Result<(), StoreError> {
        let mut attempt = self.attempt.lock().await;
        self.end(&mut attempt).await;
        self.remove_stored().await
    }
}
