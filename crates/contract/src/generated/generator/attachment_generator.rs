use super::super::wirespec::*;
use regex;
use super::super::model::attachment::Attachment;
use super::super::model::attachment_id::AttachmentId;
use super::super::model::attachment_kind::AttachmentKind;
use super::attachment_id_generator::AttachmentIdGenerator;
use super::attachment_kind_generator::AttachmentKindGenerator;

pub struct AttachmentGenerator;
impl AttachmentGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> Attachment {
        return Attachment { attachment_id: generator.generate(vec![path.as_slice(), vec![String::from("attachmentId")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| AttachmentIdGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<AttachmentId>() }), name: generator.generate(vec![path.as_slice(), vec![String::from("name")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), media_type: generator.generate(vec![path.as_slice(), vec![String::from("mediaType")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), size: generator.generate(vec![path.as_slice(), vec![String::from("size")].as_slice()].concat(), GeneratorFieldInteger64 { min: None, max: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), kind: generator.generate(vec![path.as_slice(), vec![String::from("kind")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| AttachmentKindGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<AttachmentKind>() }) };
    }
}
