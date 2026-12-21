use super::super::wirespec::*;
use regex;
use super::super::model::user_message::UserMessage;
use super::super::model::user_role::UserRole;
use super::super::model::message_id::MessageId;
use super::super::model::instant::Instant;
use super::super::model::attachment::Attachment;
use super::user_role_generator::UserRoleGenerator;
use super::message_id_generator::MessageIdGenerator;
use super::instant_generator::InstantGenerator;
use super::attachment_generator::AttachmentGenerator;

pub struct UserMessageGenerator;
impl UserMessageGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> UserMessage {
        return UserMessage { role: generator.generate(vec![path.as_slice(), vec![String::from("role")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| UserRoleGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<UserRole>() }), message_id: generator.generate(vec![path.as_slice(), vec![String::from("messageId")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| MessageIdGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<MessageId>() }), authored_at: generator.generate(vec![path.as_slice(), vec![String::from("authoredAt")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| InstantGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<Instant>() }), text: generator.generate(vec![path.as_slice(), vec![String::from("text")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), mode: generator.generate(vec![path.as_slice(), vec![String::from("mode")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), attachments: generator.generate(vec![path.as_slice(), vec![String::from("attachments")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldArray { generate: Box::new(|p1| generator.generate(p1, GeneratorFieldShape { annotations: std::collections::HashMap::from([(String::from("attachmentId"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("name"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("mediaType"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("size"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("kind"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new())]), generate: Box::new(|p2| AttachmentGenerator::generate(generator, p2)), r#type: std::any::TypeId::of::<Attachment>() })) })) }), interrupted: generator.generate(vec![path.as_slice(), vec![String::from("interrupted")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
