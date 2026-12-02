use super::super::wirespec::*;
use regex;
use super::super::model::link_kind::LinkKind;

pub struct LinkKindGenerator;
impl LinkKindGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> LinkKind {
        return LinkKind::from_label(generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldEnum { values: vec![String::from("TASK"), String::from("MAIL")], annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new(), r#type: std::any::TypeId::of::<LinkKind>() }).as_str()).expect("Unknown LinkKind");
    }
}
