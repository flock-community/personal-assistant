use super::super::wirespec::*;
use regex;
use super::super::model::secret_status::SecretStatus;

pub struct SecretStatusGenerator;
impl SecretStatusGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> SecretStatus {
        return SecretStatus { name: generator.generate(vec![path.as_slice(), vec![String::from("name")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), source: generator.generate(vec![path.as_slice(), vec![String::from("source")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), set: generator.generate(vec![path.as_slice(), vec![String::from("set")].as_slice()].concat(), GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
