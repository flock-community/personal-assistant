use super::super::wirespec::*;
use regex;
use super::super::model::assistant_name::AssistantName;

pub struct AssistantNameGenerator;
impl AssistantNameGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> AssistantName {
        return AssistantName { name: generator.generate(vec![path.as_slice(), vec![String::from("name")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
