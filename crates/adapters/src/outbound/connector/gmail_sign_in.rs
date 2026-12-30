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
const ADDRESS: &str = "GMAIL_ADDRESS";
const APP_PASSWORD: &str = "GMAIL_APP_PASSWORD";
const NAMES: [&str; 5] = [CLIENT_ID, CLIENT_SECRET, REFRESH_TOKEN, ADDRESS, APP_PASSWORD];
const START_TIMEOUT: Duration = Duration::from_secs(10);
/// More than the Connector gives one login.
const LOGIN_TIMEOUT: Duration = Duration::from_secs(30);

/// The credentials Gmail runs with. A client id and its secret come from one place, and a token only goes with the
/// client it was given for: the environment's client wins over a stored one, and a token in the environment without a
/// client there is not used. A stored address with its app password is used only when there is no client at all, so the
/// Connector gets the credentials of one way in (ADR 0089). An app password is never read from the environment.
#[derive(Default)]
pub struct GmailCredentials {
    client: Option<(SecretSource, String, String)>,
    token: Option<(SecretSource, String)>,
    app_password: Option<(String, String)>,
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
                app_password: None,
            },
            (None, Some((id, secret))) => Self {
                client: Some((SecretSource::Stored, id, secret)),
                token: stored_token,
                app_password: None,
            },
            (None, None) => Self {
                app_password: storage.get(ADDRESS)?.zip(storage.get(APP_PASSWORD)?),
                ..Self::default()
            },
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
        if let Some((address, password)) = &self.app_password {
            variables.insert(ADDRESS.into(), address.clone());
            variables.insert(APP_PASSWORD.into(), password.clone());
        }
        variables
    }
}

#[derive(Default)]
struct Progress {
    waiting: Option<String>,
    problem: Option<String>,
}

/// The sign-in to Gmail (ADR 0088, ADR 0089): the Connector program runs the OAuth consent flow or tries the app password, and reaches Google; this adapter
/// keeps the credentials in the Feature's own storage, under the names of the environment variables, and gives
/// new ones to the running Connector.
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

    /// Has the Connector program log in once. The error is one of the program's fixed texts.
    async fn try_login(&self, environment: &HashMap<String, String>) -> Result<(), String> {
        let answer = login_answer(&self.program, environment).await;
        if answer["ok"] == true {
            return Ok(());
        }
        Err(answer["error"].as_str().unwrap_or("the login could not be tried").to_string())
    }

    fn remove_stored(&self, names: &[&str]) -> Result<(), StoreError> {
        for name in names {
            self.storage.remove(name)?;
        }
        self.use_stored()
    }

    /// Gives the running Connector the credentials as they are now.
    fn use_stored(&self) -> Result<(), StoreError> {
        if let Some(connector) = &self.connector {
            connector.use_environment(self.environment_with(&self.credentials()?));
        }
        Ok(())
    }
}

/// What the Connector program answers to `login`; Null when it does not answer.
pub(super) async fn login_answer(program: &str, environment: &HashMap<String, String>) -> Value {
    let answer = async {
        let mut child = spawn(program, &["login".into()], environment).ok()?;
        next_message(&mut BufReader::new(child.stdout.take()?).lines()).await
    };
    tokio::time::timeout(LOGIN_TIMEOUT, answer).await.ok().flatten().unwrap_or_default()
}

/// Whether the text reads as a whole mail address, such as `name@example.org`.
pub(super) fn is_address(text: &str) -> bool {
    let whole = text
        .split_once('@')
        .is_some_and(|(name, domain)| !name.is_empty() && domain.contains('.') && !domain.contains('@'));
    whole && text.len() <= 254 && !text.contains(|c: char| c.is_whitespace() || c.is_control())
}

/// The 16 letters of an app password, which Google shows in groups of 4. The user's own password is refused here: Google
/// does not take it, and it must not be kept.
fn app_password(entered: &str) -> Option<String> {
    let letters: String = entered.chars().filter(|c| !c.is_whitespace()).collect();
    (letters.len() == 16 && letters.chars().all(|c| c.is_ascii_alphanumeric())).then_some(letters)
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
            address: self.storage.get(ADDRESS)?.is_some(),
            app_password: credentials.app_password.is_some(),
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
        self.remove_stored(&NAMES)?;
        self.storage.set(CLIENT_ID, &id)?;
        self.storage.set(CLIENT_SECRET, &secret)?;
        Ok(Ok(()))
    }

    async fn set_address(&self, address: &str) -> Result<Result<(), String>, StoreError> {
        let address = address.trim();
        if !is_address(address) {
            return Ok(Err("enter the whole address, such as name@gmail.com".into()));
        }
        let _attempt = self.attempt.lock().await;
        self.remove_stored(&[APP_PASSWORD])?;
        self.storage.set(ADDRESS, address)?;
        Ok(Ok(()))
    }

    async fn set_app_password(&self, password: &str) -> Result<Result<(), String>, StoreError> {
        let Some(password) = app_password(password) else {
            return Ok(Err(
                "an app password is 16 letters; make one at myaccount.google.com/apppasswords. Do not \
                           enter the password of your Google account"
                    .into(),
            ));
        };
        let mut attempt = self.attempt.lock().await;
        // Before the address is read: a Google sign-in that ends now would remove it.
        self.end(&mut attempt).await;
        let Some(address) = self.storage.get(ADDRESS)? else {
            return Ok(Err("enter your Gmail address first".into()));
        };
        let tried = GmailCredentials {
            app_password: Some((address.clone(), password.clone())),
            ..GmailCredentials::default()
        };
        if let Err(why) = self.try_login(&self.environment_with(&tried)).await {
            return Ok(Err(why));
        }
        for name in [CLIENT_ID, CLIENT_SECRET, REFRESH_TOKEN] {
            self.storage.remove(name)?;
        }
        self.storage.set(APP_PASSWORD, &password)?;
        self.use_stored()?;
        Ok(Ok(()))
    }

    async fn remove_app_password(&self, address: bool) -> Result<(), StoreError> {
        let _attempt = self.attempt.lock().await;
        self.remove_stored(if address { &[APP_PASSWORD, ADDRESS] } else { &[APP_PASSWORD] })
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
                storage.remove(ADDRESS)?;
                storage.remove(APP_PASSWORD)?;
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
        self.remove_stored(&NAMES)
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
        NAMES[..3].iter().map(|name| variables.get(*name).cloned().unwrap_or_default()).collect()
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

    #[test]
    fn an_app_password_is_used_only_without_a_client_and_never_with_one() {
        let names = |environment: &[&str], stored: &[&str]| {
            let store: Arc<dyn ExtensionStore> = Arc::new(InMemoryStore::default());
            let storage = ExtensionStorage::new(store, "gmail");
            for name in stored {
                storage.set(name, "stored").unwrap();
            }
            let variable = |name: &str| environment.contains(&name).then(|| "environment".to_string());
            let mut names: Vec<String> =
                GmailCredentials::resolve(variable, &storage).unwrap().variables().into_keys().collect();
            names.sort();
            names
        };
        let own = [ADDRESS, APP_PASSWORD];
        assert_eq!(names(&[], &own), own);
        assert_eq!(names(&[REFRESH_TOKEN], &own), own);
        assert_eq!(names(&[], &NAMES), [CLIENT_ID, CLIENT_SECRET, REFRESH_TOKEN]);
        assert_eq!(names(&NAMES[..3], &own), [CLIENT_ID, CLIENT_SECRET, REFRESH_TOKEN]);
        assert!(names(&own, &[]).is_empty());
        assert!(names(&[], &[ADDRESS]).is_empty());
    }

    #[test]
    fn an_app_password_is_sixteen_letters_and_a_password_of_the_account_is_not_kept() {
        assert_eq!(app_password(" abcd efgh ijkl mnop ").as_deref(), Some("abcdefghijklmnop"));
        assert_eq!(app_password("abcd\u{a0}efgh\u{a0}ijkl\u{a0}mnop").as_deref(), Some("abcdefghijklmnop"));
        for other in ["hunter2", "correct-horse-ba", "abcdefghijklmnopq", ""] {
            assert_eq!(app_password(other), None);
        }
    }
}
