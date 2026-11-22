use super::super::wirespec::*;
use regex;
use super::super::model::approval_choice::ApprovalChoice;

pub struct ApprovalChoiceGenerator;
impl ApprovalChoiceGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> ApprovalChoice {
        return ApprovalChoice::from_label(generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldEnum { values: vec![String::from("ONCE"), String::from("SESSION"), String::from("ALWAYS"), String::from("DENY")], annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new(), r#type: std::any::TypeId::of::<ApprovalChoice>() }).as_str()).expect("Unknown ApprovalChoice");
    }
}
