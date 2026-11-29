use super::super::wirespec::*;
use regex;
use super::super::model::approval_origin::ApprovalOrigin;

pub struct ApprovalOriginGenerator;
impl ApprovalOriginGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> ApprovalOrigin {
        return ApprovalOrigin::from_label(generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldEnum { values: vec![String::from("MODEL"), String::from("BUTTON")], annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new(), r#type: std::any::TypeId::of::<ApprovalOrigin>() }).as_str()).expect("Unknown ApprovalOrigin");
    }
}
