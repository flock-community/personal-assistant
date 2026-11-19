use super::super::wirespec::*;
use regex;
use super::super::model::link::Link;
use super::super::model::link_kind::LinkKind;
use super::link_kind_generator::LinkKindGenerator;

pub struct LinkGenerator;
impl LinkGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> Link {
        return Link { kind: generator.generate(vec![path.as_slice(), vec![String::from("kind")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| LinkKindGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<LinkKind>() }), id: generator.generate(vec![path.as_slice(), vec![String::from("id")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), title: generator.generate(vec![path.as_slice(), vec![String::from("title")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
