use super::super::wirespec::*;
use regex;
use super::super::model::instant::Instant;

pub struct InstantGenerator;
impl InstantGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> Instant {
        return Instant { value: generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
