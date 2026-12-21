use super::super::wirespec::*;
use regex;
use super::super::model::ordinal::Ordinal;

pub struct OrdinalGenerator;
impl OrdinalGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> Ordinal {
        return Ordinal { value: generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldInteger64 { min: Some(0_i64), max: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
