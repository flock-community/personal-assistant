use super::super::wirespec::*;
use regex;
use super::super::model::send_messages_receipt::SendMessagesReceipt;
use super::super::model::session_id::SessionId;
use super::super::model::message_id::MessageId;
use super::session_id_generator::SessionIdGenerator;
use super::message_id_generator::MessageIdGenerator;

pub struct SendMessagesReceiptGenerator;
impl SendMessagesReceiptGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> SendMessagesReceipt {
        return SendMessagesReceipt { session_id: generator.generate(vec![path.as_slice(), vec![String::from("sessionId")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| SessionIdGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<SessionId>() }), accepted: generator.generate(vec![path.as_slice(), vec![String::from("accepted")].as_slice()].concat(), GeneratorFieldArray { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p1| MessageIdGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<MessageId>() })) }) };
    }
}
