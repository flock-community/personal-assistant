use super::super::wirespec::*;
use regex;
use super::super::model::assistant_role::AssistantRole;

pub struct AssistantRoleGenerator;
impl AssistantRoleGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> AssistantRole {
        return AssistantRole::from_label(generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldEnum { values: vec![String::from("ASSISTANT")], annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new(), r#type: std::any::TypeId::of::<AssistantRole>() }).as_str()).expect("Unknown AssistantRole");
    }
}
