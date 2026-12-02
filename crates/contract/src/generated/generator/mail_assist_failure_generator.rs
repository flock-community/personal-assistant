use super::super::wirespec::*;
use regex;
use super::super::model::mail_assist_failure::MailAssistFailure;
use super::super::model::mail_assist_failure_cause::MailAssistFailureCause;
use super::super::model::instant::Instant;
use super::mail_assist_failure_cause_generator::MailAssistFailureCauseGenerator;
use super::instant_generator::InstantGenerator;

pub struct MailAssistFailureGenerator;
impl MailAssistFailureGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> MailAssistFailure {
        return MailAssistFailure { cause: generator.generate(vec![path.as_slice(), vec![String::from("cause")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| MailAssistFailureCauseGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<MailAssistFailureCause>() }), tries: generator.generate(vec![path.as_slice(), vec![String::from("tries")].as_slice()].concat(), GeneratorFieldInteger64 { min: None, max: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), failed_at: generator.generate(vec![path.as_slice(), vec![String::from("failedAt")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| InstantGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<Instant>() }) };
    }
}
