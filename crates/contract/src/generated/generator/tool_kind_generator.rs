use super::super::wirespec::*;
use regex;
use super::super::model::tool_kind::ToolKind;

pub struct ToolKindGenerator;
impl ToolKindGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> ToolKind {
        return ToolKind::from_label(generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldEnum { values: vec![String::from("LOOKUP"), String::from("OUTWARD_ACT")], annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new(), r#type: std::any::TypeId::of::<ToolKind>() }).as_str()).expect("Unknown ToolKind");
    }
}
