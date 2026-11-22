use super::super::wirespec::*;
use regex;
use super::super::model::approval_id::ApprovalId;

pub struct ApprovalIdGenerator;
impl ApprovalIdGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> ApprovalId {
        return ApprovalId { value: generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
