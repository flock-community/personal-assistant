use super::super::wirespec::*;
use regex;
use super::super::model::mail_run_close::MailRunClose;

pub struct MailRunCloseGenerator;
impl MailRunCloseGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> MailRunClose {
        return MailRunClose::from_label(generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldEnum { values: vec![String::from("KEPT"), String::from("SKIPPED")], annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new(), r#type: std::any::TypeId::of::<MailRunClose>() }).as_str()).expect("Unknown MailRunClose");
    }
}
