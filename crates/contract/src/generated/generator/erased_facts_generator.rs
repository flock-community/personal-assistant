use super::super::wirespec::*;
use regex;
use super::super::model::erased_facts::ErasedFacts;

pub struct ErasedFactsGenerator;
impl ErasedFactsGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> ErasedFacts {
        return ErasedFacts { erased: generator.generate(vec![path.as_slice(), vec![String::from("erased")].as_slice()].concat(), GeneratorFieldArray { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
