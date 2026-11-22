use super::super::wirespec::*;
use regex;
use super::super::model::sync_token::SyncToken;

pub struct SyncTokenGenerator;
impl SyncTokenGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> SyncToken {
        return SyncToken { token: generator.generate(vec![path.as_slice(), vec![String::from("token")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
