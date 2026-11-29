use super::super::wirespec::*;
use regex;
use super::super::model::send_messages::SendMessages;
use super::super::model::session_id::SessionId;
use super::super::model::client_group_ref::ClientGroupRef;
use super::super::model::user_message::UserMessage;
use super::session_id_generator::SessionIdGenerator;
use super::client_group_ref_generator::ClientGroupRefGenerator;
use super::user_message_generator::UserMessageGenerator;

pub struct SendMessagesGenerator;
impl SendMessagesGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> SendMessages {
        return SendMessages { session_id: generator.generate(vec![path.as_slice(), vec![String::from("sessionId")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p1| SessionIdGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<SessionId>() })) }), client_group_ref: generator.generate(vec![path.as_slice(), vec![String::from("clientGroupRef")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p1| ClientGroupRefGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<ClientGroupRef>() })) }), messages: generator.generate(vec![path.as_slice(), vec![String::from("messages")].as_slice()].concat(), GeneratorFieldArray { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::from([(String::from("role"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("messageId"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("authoredAt"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("text"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("mode"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("attachments"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("interrupted"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new())]), generate: Box::new(|p1| UserMessageGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<UserMessage>() })) }) };
    }
}
