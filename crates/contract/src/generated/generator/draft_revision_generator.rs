use super::super::wirespec::*;
use regex;
use super::super::model::draft_revision::DraftRevision;

pub struct DraftRevisionGenerator;
impl DraftRevisionGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> DraftRevision {
        return DraftRevision { body: generator.generate(vec![path.as_slice(), vec![String::from("body")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
