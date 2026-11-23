use super::super::wirespec::*;
use regex;
use super::super::model::mail_message::MailMessage;

pub struct MailMessageGenerator;
impl MailMessageGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> MailMessage {
        return MailMessage { id: generator.generate(vec![path.as_slice(), vec![String::from("id")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), from: generator.generate(vec![path.as_slice(), vec![String::from("from")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), to: generator.generate(vec![path.as_slice(), vec![String::from("to")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), subject: generator.generate(vec![path.as_slice(), vec![String::from("subject")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), date: generator.generate(vec![path.as_slice(), vec![String::from("date")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), body: generator.generate(vec![path.as_slice(), vec![String::from("body")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), truncated: generator.generate(vec![path.as_slice(), vec![String::from("truncated")].as_slice()].concat(), GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
