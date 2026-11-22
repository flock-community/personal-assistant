use super::super::wirespec::*;
use regex;
use super::super::model::mail_summary_text::MailSummaryText;

pub struct MailSummaryTextGenerator;
impl MailSummaryTextGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> MailSummaryText {
        return MailSummaryText { summary: generator.generate(vec![path.as_slice(), vec![String::from("summary")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
