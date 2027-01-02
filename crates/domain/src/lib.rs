//! The pure core of the personal assistant: the model of the user, Context Assembly, Recall ranking, Extraction
//! planning, Consolidation prompts and the Notebook and Audit Export templates. No IO lives here (ADR 0012).

pub mod address;
pub mod attachment;
pub mod audit;
pub mod calendar;
pub mod connector;
pub mod consolidation;
pub mod context;
pub mod delegation;
pub mod egress;
pub mod extraction;
pub mod follow;
pub mod mail;
pub mod matter;
pub mod model;
pub mod modes;
pub mod notebook;
pub mod recall;
pub mod round;
pub mod tasks;
pub mod vault;
pub mod vault_merge;

mod format;
