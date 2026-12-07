use super::super::wirespec::*;
use regex;
use super::super::model::mail_run_row_state::MailRunRowState;

pub struct MailRunRowStateGenerator;
impl MailRunRowStateGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> MailRunRowState {
        return MailRunRowState::from_label(generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldEnum { values: vec![String::from("PROPOSED"), String::from("INSTRUCTING"), String::from("NO_VERDICT"), String::from("NO_PROPOSAL")], annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new(), r#type: std::any::TypeId::of::<MailRunRowState>() }).as_str()).expect("Unknown MailRunRowState");
    }
}
