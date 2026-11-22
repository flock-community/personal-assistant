use super::super::wirespec::*;
use regex;
use super::super::model::built_in_mode::BuiltInMode;

pub struct BuiltInModeGenerator;
impl BuiltInModeGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> BuiltInMode {
        return BuiltInMode { name: generator.generate(vec![path.as_slice(), vec![String::from("name")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), symbol: generator.generate(vec![path.as_slice(), vec![String::from("symbol")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), description: generator.generate(vec![path.as_slice(), vec![String::from("description")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), command: generator.generate(vec![path.as_slice(), vec![String::from("command")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), prompt: generator.generate(vec![path.as_slice(), vec![String::from("prompt")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
