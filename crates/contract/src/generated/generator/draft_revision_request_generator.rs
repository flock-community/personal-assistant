use super::super::wirespec::*;
use regex;
use super::super::model::draft_revision_request::DraftRevisionRequest;

pub struct DraftRevisionRequestGenerator;
impl DraftRevisionRequestGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> DraftRevisionRequest {
        return DraftRevisionRequest { current: generator.generate(vec![path.as_slice(), vec![String::from("current")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), instruction: generator.generate(vec![path.as_slice(), vec![String::from("instruction")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
