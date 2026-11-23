use super::super::wirespec::*;
use regex;
use super::super::model::client_group_ref::ClientGroupRef;

pub struct ClientGroupRefGenerator;
impl ClientGroupRefGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> ClientGroupRef {
        return ClientGroupRef { value: generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
