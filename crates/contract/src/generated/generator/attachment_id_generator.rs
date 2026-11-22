use super::super::wirespec::*;
use regex;
use super::super::model::attachment_id::AttachmentId;

pub struct AttachmentIdGenerator;
impl AttachmentIdGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> AttachmentId {
        return AttachmentId { value: generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldString { regex: Some(String::from("^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$")), annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
