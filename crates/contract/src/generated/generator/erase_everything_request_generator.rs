use super::super::wirespec::*;
use regex;
use super::super::model::erase_everything_request::EraseEverythingRequest;

pub struct EraseEverythingRequestGenerator;
impl EraseEverythingRequestGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> EraseEverythingRequest {
        return EraseEverythingRequest { confirmation: generator.generate(vec![path.as_slice(), vec![String::from("confirmation")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), vault_notes: generator.generate(vec![path.as_slice(), vec![String::from("vaultNotes")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
