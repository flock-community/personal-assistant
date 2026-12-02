use super::super::wirespec::*;
use regex;
use super::super::model::mail_assist_failure_cause::MailAssistFailureCause;

pub struct MailAssistFailureCauseGenerator;
impl MailAssistFailureCauseGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> MailAssistFailureCause {
        return MailAssistFailureCause::from_label(generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldEnum { values: vec![String::from("MAILBOX"), String::from("MODEL"), String::from("NO_ROOM")], annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new(), r#type: std::any::TypeId::of::<MailAssistFailureCause>() }).as_str()).expect("Unknown MailAssistFailureCause");
    }
}
