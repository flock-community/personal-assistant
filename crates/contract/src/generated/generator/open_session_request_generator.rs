use super::super::wirespec::*;
use regex;
use super::super::model::open_session_request::OpenSessionRequest;

pub struct OpenSessionRequestGenerator;
impl OpenSessionRequestGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> OpenSessionRequest {
        return OpenSessionRequest { onboarding: generator.generate(vec![path.as_slice(), vec![String::from("onboarding")].as_slice()].concat(), GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
