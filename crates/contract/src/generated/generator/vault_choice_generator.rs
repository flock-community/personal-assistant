use super::super::wirespec::*;
use regex;
use super::super::model::vault_choice::VaultChoice;

pub struct VaultChoiceGenerator;
impl VaultChoiceGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> VaultChoice {
        return VaultChoice { path: generator.generate(vec![path.as_slice(), vec![String::from("path")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), writable_folder: generator.generate(vec![path.as_slice(), vec![String::from("writableFolder")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
