use super::super::wirespec::*;
use regex;
use super::super::model::mail_assist_limit::MailAssistLimit;

pub struct MailAssistLimitGenerator;
impl MailAssistLimitGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> MailAssistLimit {
        return MailAssistLimit { cap: generator.generate(vec![path.as_slice(), vec![String::from("cap")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldInteger64 { min: None, max: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), ttl_days: generator.generate(vec![path.as_slice(), vec![String::from("ttlDays")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldInteger64 { min: None, max: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
