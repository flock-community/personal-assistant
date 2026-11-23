use super::super::wirespec::*;
use regex;
use super::super::model::task_done::TaskDone;

pub struct TaskDoneGenerator;
impl TaskDoneGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> TaskDone {
        return TaskDone { done: generator.generate(vec![path.as_slice(), vec![String::from("done")].as_slice()].concat(), GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
