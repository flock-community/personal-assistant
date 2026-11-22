use super::super::wirespec::*;
use regex;
use super::super::model::mail_draft_body::MailDraftBody;

pub struct MailDraftBodyGenerator;
impl MailDraftBodyGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> MailDraftBody {
        return MailDraftBody { body: generator.generate(vec![path.as_slice(), vec![String::from("body")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
