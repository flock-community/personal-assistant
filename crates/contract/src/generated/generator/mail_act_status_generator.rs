use super::super::wirespec::*;
use regex;
use super::super::model::mail_act_status::MailActStatus;

pub struct MailActStatusGenerator;
impl MailActStatusGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> MailActStatus {
        return MailActStatus::from_label(generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldEnum { values: vec![String::from("DONE"), String::from("APPROVAL_NEEDED"), String::from("DENIED"), String::from("STAYS")], annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new(), r#type: std::any::TypeId::of::<MailActStatus>() }).as_str()).expect("Unknown MailActStatus");
    }
}
