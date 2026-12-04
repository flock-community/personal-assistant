use super::super::wirespec::*;
use regex;
use super::super::model::attachment_ref::AttachmentRef;
use super::super::model::attachment_id::AttachmentId;
use super::attachment_id_generator::AttachmentIdGenerator;

pub struct AttachmentRefGenerator;
impl AttachmentRefGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> AttachmentRef {
        return AttachmentRef { attachment_id: generator.generate(vec![path.as_slice(), vec![String::from("attachmentId")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| AttachmentIdGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<AttachmentId>() }) };
    }
}
