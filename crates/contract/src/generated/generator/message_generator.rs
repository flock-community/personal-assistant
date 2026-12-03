use super::super::wirespec::*;
use regex;
use super::super::model::message::Message;
use super::assistant_message_generator::AssistantMessageGenerator;
use super::user_message_generator::UserMessageGenerator;

pub struct MessageGenerator;
impl MessageGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> Message {
        let variant = generator.generate(vec![path.as_slice(), vec![String::from("variant")].as_slice()].concat(), GeneratorFieldUnion { variants: vec![String::from("AssistantMessage"), String::from("UserMessage")], annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new(), r#type: std::any::TypeId::of::<Message>() });
        match variant.as_str() {
            "AssistantMessage" => {
                return Message::AssistantMessage(AssistantMessageGenerator::generate(generator, vec![path.as_slice(), vec![String::from("AssistantMessage")].as_slice()].concat()));
            }
            "UserMessage" => {
                return Message::UserMessage(UserMessageGenerator::generate(generator, vec![path.as_slice(), vec![String::from("UserMessage")].as_slice()].concat()));
            }
            _ => {
                panic!("Unknown variant of Message");
            }
        }
    }
}
