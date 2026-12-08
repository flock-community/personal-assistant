use super::super::wirespec::*;
use regex;
use super::super::model::mail_run_row_closed::MailRunRowClosed;

pub struct MailRunRowClosedGenerator;
impl MailRunRowClosedGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> MailRunRowClosed {
        return MailRunRowClosed::from_label(generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldEnum { values: vec![String::from("ARCHIVED"), String::from("KEPT"), String::from("SKIPPED"), String::from("APPLIED"), String::from("SPAM"), String::from("GONE")], annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new(), r#type: std::any::TypeId::of::<MailRunRowClosed>() }).as_str()).expect("Unknown MailRunRowClosed");
    }
}
