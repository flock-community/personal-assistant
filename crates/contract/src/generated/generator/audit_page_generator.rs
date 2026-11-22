use super::super::wirespec::*;
use regex;
use super::super::model::audit_page::AuditPage;

pub struct AuditPageGenerator;
impl AuditPageGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> AuditPage {
        return AuditPage { path: generator.generate(vec![path.as_slice(), vec![String::from("path")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), title: generator.generate(vec![path.as_slice(), vec![String::from("title")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), markdown: generator.generate(vec![path.as_slice(), vec![String::from("markdown")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
