use super::super::wirespec::*;
use regex;
use super::super::model::message::Message;
use super::user_message_generator::UserMessageGenerator;
use super::assistant_message_generator::AssistantMessageGenerator;

pub struct MessageGenerator;
impl MessageGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> Message {
        let variant = generator.generate(vec![path.as_slice(), vec![String::from("variant")].as_slice()].concat(), GeneratorFieldUnion { variants: vec![String::from("UserMessage"), String::from("AssistantMessage")], annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new(), r#type: std::any::TypeId::of::<Message>() });
        match variant.as_str() {
            "UserMessage" => {
                return Message::UserMessage(UserMessageGenerator::generate(generator, vec![path.as_slice(), vec![String::from("UserMessage")].as_slice()].concat()));
            }
            "AssistantMessage" => {
                return Message::AssistantMessage(AssistantMessageGenerator::generate(generator, vec![path.as_slice(), vec![String::from("AssistantMessage")].as_slice()].concat()));
            }
            _ => {
                panic!("Unknown variant of Message");
            }
        }
    }
}
