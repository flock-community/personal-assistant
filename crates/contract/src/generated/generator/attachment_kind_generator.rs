use super::super::wirespec::*;
use regex;
use super::super::model::attachment_kind::AttachmentKind;

pub struct AttachmentKindGenerator;
impl AttachmentKindGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> AttachmentKind {
        return AttachmentKind::from_label(generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldEnum { values: vec![String::from("IMAGE"), String::from("VIDEO"), String::from("DOCUMENT"), String::from("FILE")], annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new(), r#type: std::any::TypeId::of::<AttachmentKind>() }).as_str()).expect("Unknown AttachmentKind");
    }
}
