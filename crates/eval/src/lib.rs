//! The evaluation harness: replays recorded cases through the real Recall, Context Assembly, reply and Extraction,
//! or sends them to a model server or router as they are, and scores what comes back. It measures; it does not fail
//! on a low score, except `mail-verdict`, `mail-run-summary` and `matters`, which have a pass bar. Each suite appends its rows to
//! its file in `results/`.

pub mod backstory_cost;
pub mod commit;
pub mod extraction;
pub mod harness;
pub mod history;
pub mod injection;
pub mod lookup;
pub mod mail_run_summary;
pub mod mail_verdict;
pub mod matters;
pub mod prefix_reuse;
pub mod recall;
pub mod replay;
pub mod router;
pub mod session_state;
pub mod sparring;
