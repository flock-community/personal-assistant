use super::super::wirespec::*;
use regex;
use super::super::model::blocked_kind::BlockedKind;

pub struct BlockedKindGenerator;
impl BlockedKindGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> BlockedKind {
        return BlockedKind::from_label(generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldEnum { values: vec![String::from("TOOL"), String::from("HOST")], annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new(), r#type: std::any::TypeId::of::<BlockedKind>() }).as_str()).expect("Unknown BlockedKind");
    }
}
