use super::super::wirespec::*;
use regex;
use super::super::model::session_mail::SessionMail;

pub struct SessionMailGenerator;
impl SessionMailGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> SessionMail {
        return SessionMail { mail_id: generator.generate(vec![path.as_slice(), vec![String::from("mailId")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
