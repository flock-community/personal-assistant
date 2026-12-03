use super::super::wirespec::*;
use regex;
use super::super::model::notebook::Notebook;
use super::super::model::notebook_page::NotebookPage;
use super::notebook_page_generator::NotebookPageGenerator;

pub struct NotebookGenerator;
impl NotebookGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> Notebook {
        return Notebook { markdown: generator.generate(vec![path.as_slice(), vec![String::from("markdown")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), pages: generator.generate(vec![path.as_slice(), vec![String::from("pages")].as_slice()].concat(), GeneratorFieldArray { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::from([(String::from("title"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("kind"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("markdown"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("mailQuery"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new())]), generate: Box::new(|p1| NotebookPageGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<NotebookPage>() })) }) };
    }
}
