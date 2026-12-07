use super::super::wirespec::*;
use regex;
use super::super::model::mail_run_outcome::MailRunOutcome;

pub struct MailRunOutcomeGenerator;
impl MailRunOutcomeGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> MailRunOutcome {
        return MailRunOutcome::from_label(generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldEnum { values: vec![String::from("DONE"), String::from("STOPPED"), String::from("REFUSED"), String::from("MAILBOX_ERROR"), String::from("FAILED")], annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new(), r#type: std::any::TypeId::of::<MailRunOutcome>() }).as_str()).expect("Unknown MailRunOutcome");
    }
}
