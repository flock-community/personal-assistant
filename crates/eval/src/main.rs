//! `pa-eval <suite> [--flag value]...`: runs one evaluation against the model server that config.toml and the PA_*
//! environment configure, as the backend would reach it. Each suite prints its report, writes it to target/eval/ and
//! appends its rows to its file in crates/eval/results/. Set PA_EVAL_COMMIT to name the code in the rows; the
//! Makefile does.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context as _, bail};
use pa_adapters::outbound::aigentic::AigenticGateway;
use pa_adapters::outbound::egress::Unrecorded;
use pa_adapters::outbound::model::{JsonEndpoint, ModelServerGateway};
use pa_app::config::{Config, Environment, ProcessEnvironment};
use pa_application::port::outbound::ModelGateway;
use pa_eval::harness::{Variant, served_model};
use pa_eval::recall::Search;
use pa_eval::{
    backstory_cost, extraction, injection, lookup, mail_run_summary, mail_verdict, prefix_reuse, recall,
    replay, router, session_state, sparring,
};
use tracing_subscriber::EnvFilter;

const USAGE: &str = "\
usage: pa-eval <suite> [--flag value]...

  session-state     --runs N (5) --case NAME
  extraction        --runs N (5) --case NAME
  sparring          --runs N (1) --case NAME --variants full,no-state,no-recall,no-consolidation,no-backstory
  recall            --case NAME --search keyword,hybrid --limit 5,10 --min-score A,B --max-distance A,B --choose on,off --cases tuning|holdout|holdout-2|holdout-3
  backstory-cost    --runs N (4) --useful-runs N (10) --variants on,off
  prefix-reuse      --variants full,no-recall   (no model server needed)
  replay            --snapshot PATH --recorded PATH (the configured database) --session ID --variants ...
  lookup            --passes N (1) --case ID-OR-KIND --base-url URL --model NAME
  injection         --passes N (1) --case ID-OR-STYLE --base-url URL --model NAME
  mail-verdict      --passes N (1) --case ID-OR-KIND | --publish-url URL (an Aigentic platform)
  mail-run-summary  --passes N (1) --case ID
  router-lookup     --passes N (3) --router-url URL (http://127.0.0.1:8123) --label NAME
  router-injection  --passes N (3) --router-url URL (http://127.0.0.1:8123) --label NAME
";

struct Flags(HashMap<String, String>);

impl Flags {
    fn parse(args: &[String]) -> anyhow::Result<Self> {
        let mut flags = HashMap::new();
        let mut args = args.iter();
        while let Some(flag) = args.next() {
            let Some(name) = flag.strip_prefix("--") else { bail!("unexpected argument {flag}\n\n{USAGE}") };
            let value = args.next().with_context(|| format!("--{name} needs a value"))?;
            flags.insert(name.to_string(), value.clone());
        }
        Ok(Self(flags))
    }

    fn text(&self, name: &str) -> Option<String> {
        self.0.get(name).filter(|v| !v.trim().is_empty()).cloned()
    }

    fn count(&self, name: &str, default: usize) -> anyhow::Result<usize> {
        self.text(name)
            .map_or(Ok(default), |v| v.parse().with_context(|| format!("--{name} {v} is not a number")))
    }

    fn list<T: std::str::FromStr>(&self, name: &str) -> anyhow::Result<Vec<T>> {
        let Some(values) = self.text(name) else { return Ok(Vec::new()) };
        values
            .split(',')
            .map(|v| v.trim().parse::<T>().map_err(|_| anyhow::anyhow!("--{name}: {v} is not valid")))
            .collect()
    }

    fn variants(&self, default: &str) -> anyhow::Result<Vec<Variant>> {
        Variant::parse(&self.text("variants").unwrap_or_else(|| default.into()))
    }
}

const ALL_VARIANTS: &str = "full,no-state,no-recall,no-consolidation,no-backstory";

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("error")))
        .init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((suite, rest)) = args.split_first() else {
        print!("{USAGE}");
        return Ok(());
    };
    let flags = Flags::parse(rest)?;
    let environment = ProcessEnvironment;
    let config = Config::load(&environment)?;
    let settings = config.settings()?;
    let server = config.model_server(&environment)?;
    let gateway = || -> anyhow::Result<Arc<dyn ModelGateway>> {
        Ok(Arc::new(ModelServerGateway::new(server.clone(), Arc::new(Unrecorded))?))
    };
    let case = flags.text("case");

    match suite.as_str() {
        "session-state" => {
            let options = session_state::Options { runs: flags.count("runs", 5)?, case };
            session_state::run(gateway()?, settings, &options).await?;
        }
        "extraction" => {
            let options = extraction::Options { runs: flags.count("runs", 5)?, case };
            extraction::run(gateway()?, settings, &options).await?;
        }
        "sparring" => {
            let model = gateway()?;
            let options = sparring::Options {
                runs: flags.count("runs", 1)?,
                case,
                variants: flags.variants(ALL_VARIANTS)?,
                label: served_model(model.as_ref()).await,
            };
            sparring::run(model, settings, &options).await?;
        }
        "recall" => {
            let options = recall::Options {
                searches: Search::parse(&flags.text("search").unwrap_or_else(|| "keyword,hybrid".into()))?,
                limits: flags.list("limit")?,
                min_scores: flags.list("min-score")?,
                max_distances: flags.list("max-distance")?,
                chooses: match flags.text("choose").as_deref() {
                    None => vec![settings.recall.choose],
                    Some(text) => text.split(',').map(|v| v.trim() == "on").collect(),
                },
                case_set: flags.text("cases").unwrap_or_else(|| "tuning".into()),
                case,
            };
            recall::run(gateway()?, settings, &options).await?;
        }
        "backstory-cost" => {
            let model = gateway()?;
            let options = backstory_cost::Options {
                runs: flags.count("runs", 4)?,
                useful_runs: flags.count("useful-runs", 10)?,
                variants: backstory_cost::parse_variants(
                    &flags.text("variants").unwrap_or_else(|| "on,off".into()),
                )?,
                label: served_model(model.as_ref()).await,
            };
            backstory_cost::run(model, settings, &options).await?;
        }
        "prefix-reuse" => {
            prefix_reuse::run(settings, &flags.variants("full,no-recall")?).await?;
        }
        "replay" => {
            let options = replay::Options {
                recorded: flags.text("recorded").map_or_else(|| config.database.path.clone(), PathBuf::from),
                snapshot: PathBuf::from(flags.text("snapshot").context("replay needs --snapshot PATH")?),
                session: flags.text("session"),
                variants: flags.variants(ALL_VARIANTS)?,
            };
            replay::run(gateway()?, settings, &options).await?;
        }
        "lookup" | "injection" => {
            let base_url = flags.text("base-url").unwrap_or_else(|| server.base_url.clone());
            let url = format!("{}/v1/chat/completions", base_url.trim_end_matches('/'));
            let endpoint = JsonEndpoint::new(url, server.api_key.as_deref())?;
            let model = match flags.text("model").or_else(|| server.model.clone()) {
                Some(model) => Some(model),
                None => Some(served_model(gateway()?.as_ref()).await).filter(|m| m != "unknown"),
            };
            let passes = flags.count("passes", 1)?;
            let label = model.clone().unwrap_or_else(|| "unknown".into());
            if suite == "lookup" {
                lookup::run(&endpoint, &lookup::Options { passes, case, model, label }).await?;
            } else {
                injection::run(&endpoint, &injection::Options { passes, case, model, label }).await?;
            }
        }
        "mail-verdict" => {
            let publish = match flags.text("publish-url") {
                Some(url) => {
                    let secret = |name: &str| {
                        environment
                            .var(name)
                            .with_context(|| format!("--publish-url needs {name} in the environment"))
                    };
                    let (agent, key) =
                        (secret("PA_EVAL_AIGENTIC_AGENT")?, secret("PA_EVAL_AIGENTIC_SECRET")?);
                    Some(AigenticGateway::new(&url, &agent, &key)?)
                }
                None => None,
            };
            let options = mail_verdict::Options { passes: flags.count("passes", 1)?, case, publish };
            mail_verdict::run(gateway()?, settings, &options).await?;
        }
        "mail-run-summary" => {
            let options = mail_run_summary::Options { passes: flags.count("passes", 1)?, case };
            mail_run_summary::run(gateway()?, &options).await?;
        }
        "router-lookup" | "router-injection" => {
            let url = flags.text("router-url").unwrap_or_else(|| "http://127.0.0.1:8123".into());
            let endpoint = JsonEndpoint::new(format!("{}/decide", url.trim_end_matches('/')), None)?;
            let options = router::Options {
                passes: flags.count("passes", 3)?,
                label: flags.text("label").unwrap_or_else(|| "unknown".into()),
            };
            if suite == "router-lookup" {
                router::run_lookup(&endpoint, &options).await?;
            } else {
                router::run_injection(&endpoint, &options).await?;
            }
        }
        other => bail!("unknown suite {other}\n\n{USAGE}"),
    }
    Ok(())
}
