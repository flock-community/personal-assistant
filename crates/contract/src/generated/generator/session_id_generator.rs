use super::super::wirespec::*;
use regex;
use super::super::model::session_id::SessionId;

pub struct SessionIdGenerator;
impl SessionIdGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> SessionId {
        return SessionId { value: generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
