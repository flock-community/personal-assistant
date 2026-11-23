use super::super::wirespec::*;
use regex;
use super::super::model::notebook::Notebook;

pub struct NotebookGenerator;
impl NotebookGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> Notebook {
        return Notebook { markdown: generator.generate(vec![path.as_slice(), vec![String::from("markdown")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
