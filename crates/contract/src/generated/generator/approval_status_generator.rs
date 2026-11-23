use super::super::wirespec::*;
use regex;
use super::super::model::approval_status::ApprovalStatus;

pub struct ApprovalStatusGenerator;
impl ApprovalStatusGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> ApprovalStatus {
        return ApprovalStatus::from_label(generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldEnum { values: vec![String::from("PENDING"), String::from("ALLOWED"), String::from("DENIED"), String::from("WITHDRAWN")], annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new(), r#type: std::any::TypeId::of::<ApprovalStatus>() }).as_str()).expect("Unknown ApprovalStatus");
    }
}
