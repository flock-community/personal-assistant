use super::super::wirespec::*;
use regex;
use super::super::model::failure_reason::FailureReason;

pub struct FailureReasonGenerator;
impl FailureReasonGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> FailureReason {
        return FailureReason::from_label(generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldEnum { values: vec![String::from("OUT_OF_MEMORY"), String::from("CANCELLED"), String::from("OTHER")], annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new(), r#type: std::any::TypeId::of::<FailureReason>() }).as_str()).expect("Unknown FailureReason");
    }
}
