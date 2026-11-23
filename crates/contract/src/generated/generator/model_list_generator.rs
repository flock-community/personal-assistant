use super::super::wirespec::*;
use regex;
use super::super::model::model_list::ModelList;

pub struct ModelListGenerator;
impl ModelListGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> ModelList {
        return ModelList { current: generator.generate(vec![path.as_slice(), vec![String::from("current")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), available: generator.generate(vec![path.as_slice(), vec![String::from("available")].as_slice()].concat(), GeneratorFieldArray { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
