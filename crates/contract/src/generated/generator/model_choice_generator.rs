use super::super::wirespec::*;
use regex;
use super::super::model::model_choice::ModelChoice;

pub struct ModelChoiceGenerator;
impl ModelChoiceGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> ModelChoice {
        return ModelChoice { name: generator.generate(vec![path.as_slice(), vec![String::from("name")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
