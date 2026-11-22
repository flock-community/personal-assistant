use super::super::wirespec::*;
use regex;
use super::super::model::transcript::Transcript;

pub struct TranscriptGenerator;
impl TranscriptGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> Transcript {
        return Transcript { text: generator.generate(vec![path.as_slice(), vec![String::from("text")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
