use super::super::wirespec::*;
use regex;
use super::super::model::problem::Problem;

pub struct ProblemGenerator;
impl ProblemGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> Problem {
        return Problem { code: generator.generate(vec![path.as_slice(), vec![String::from("code")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), description: generator.generate(vec![path.as_slice(), vec![String::from("description")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
