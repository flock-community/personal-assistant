use super::super::wirespec::*;
use regex;
use super::super::model::task_base::TaskBase;

pub struct TaskBaseGenerator;
impl TaskBaseGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> TaskBase {
        return TaskBase { title: generator.generate(vec![path.as_slice(), vec![String::from("title")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), description: generator.generate(vec![path.as_slice(), vec![String::from("description")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), due: generator.generate(vec![path.as_slice(), vec![String::from("due")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
