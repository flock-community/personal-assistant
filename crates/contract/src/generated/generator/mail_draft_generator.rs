use super::super::wirespec::*;
use regex;
use super::super::model::mail_draft::MailDraft;
use super::super::model::instant::Instant;
use super::instant_generator::InstantGenerator;

pub struct MailDraftGenerator;
impl MailDraftGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> MailDraft {
        return MailDraft { body: generator.generate(vec![path.as_slice(), vec![String::from("body")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), kept_until: generator.generate(vec![path.as_slice(), vec![String::from("keptUntil")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| InstantGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<Instant>() }) };
    }
}
