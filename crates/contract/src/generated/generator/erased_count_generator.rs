use super::super::wirespec::*;
use regex;
use super::super::model::erased_count::ErasedCount;

pub struct ErasedCountGenerator;
impl ErasedCountGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> ErasedCount {
        return ErasedCount { erased: generator.generate(vec![path.as_slice(), vec![String::from("erased")].as_slice()].concat(), GeneratorFieldInteger64 { min: None, max: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
