use std::process::ExitCode;

const DEFAULT_URL: &str = "http://127.0.0.1:8080";

#[tokio::main]
async fn main() -> ExitCode {
    let url = std::env::var("PA_BACKEND_URL").ok().filter(|u| !u.trim().is_empty());
    match pa_tui::run(url.as_deref().unwrap_or(DEFAULT_URL)).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("pa-tui: {e}");
            ExitCode::FAILURE
        }
    }
}
