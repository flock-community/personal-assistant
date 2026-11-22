use super::super::wirespec::*;
use regex;
use super::super::model::voice_note_receipt::VoiceNoteReceipt;
use super::super::model::message_id::MessageId;
use super::super::model::session_id::SessionId;
use super::message_id_generator::MessageIdGenerator;
use super::session_id_generator::SessionIdGenerator;

pub struct VoiceNoteReceiptGenerator;
impl VoiceNoteReceiptGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> VoiceNoteReceipt {
        return VoiceNoteReceipt { message_id: generator.generate(vec![path.as_slice(), vec![String::from("messageId")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| MessageIdGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<MessageId>() }), session_id: generator.generate(vec![path.as_slice(), vec![String::from("sessionId")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p1| SessionIdGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<SessionId>() })) }) };
    }
}
