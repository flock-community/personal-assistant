use super::super::wirespec::*;
use regex;
use super::super::model::notebook_page::NotebookPage;

pub struct NotebookPageGenerator;
impl NotebookPageGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> NotebookPage {
        return NotebookPage { title: generator.generate(vec![path.as_slice(), vec![String::from("title")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), kind: generator.generate(vec![path.as_slice(), vec![String::from("kind")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), markdown: generator.generate(vec![path.as_slice(), vec![String::from("markdown")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), mail_query: generator.generate(vec![path.as_slice(), vec![String::from("mailQuery")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
