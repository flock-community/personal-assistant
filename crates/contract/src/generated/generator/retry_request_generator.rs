use super::super::wirespec::*;
use regex;
use super::super::model::retry_request::RetryRequest;
use super::super::model::message_id::MessageId;
use super::message_id_generator::MessageIdGenerator;

pub struct RetryRequestGenerator;
impl RetryRequestGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> RetryRequest {
        return RetryRequest { answers: generator.generate(vec![path.as_slice(), vec![String::from("answers")].as_slice()].concat(), GeneratorFieldArray { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p1| MessageIdGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<MessageId>() })) }) };
    }
}
