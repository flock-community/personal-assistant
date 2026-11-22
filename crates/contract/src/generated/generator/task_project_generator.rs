use super::super::wirespec::*;
use regex;
use super::super::model::task_project::TaskProject;

pub struct TaskProjectGenerator;
impl TaskProjectGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> TaskProject {
        return TaskProject { project_id: generator.generate(vec![path.as_slice(), vec![String::from("projectId")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
