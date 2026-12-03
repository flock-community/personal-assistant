use super::super::wirespec::*;
use regex;
use super::super::model::task_change::TaskChange;
use super::super::model::task_base::TaskBase;
use super::task_base_generator::TaskBaseGenerator;

pub struct TaskChangeGenerator;
impl TaskChangeGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> TaskChange {
        return TaskChange { title: generator.generate(vec![path.as_slice(), vec![String::from("title")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), description: generator.generate(vec![path.as_slice(), vec![String::from("description")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), due: generator.generate(vec![path.as_slice(), vec![String::from("due")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), base: generator.generate(vec![path.as_slice(), vec![String::from("base")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::from([(String::from("title"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("description"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("due"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new())]), generate: Box::new(|p1| TaskBaseGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<TaskBase>() })) }) };
    }
}
