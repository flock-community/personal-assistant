use super::super::wirespec::*;
use regex;
use super::super::model::related_page::RelatedPage;
use super::super::model::related_reason::RelatedReason;
use super::related_reason_generator::RelatedReasonGenerator;

pub struct RelatedPageGenerator;
impl RelatedPageGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> RelatedPage {
        return RelatedPage { title: generator.generate(vec![path.as_slice(), vec![String::from("title")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), kind: generator.generate(vec![path.as_slice(), vec![String::from("kind")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), reason: generator.generate(vec![path.as_slice(), vec![String::from("reason")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| RelatedReasonGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<RelatedReason>() }) };
    }
}
