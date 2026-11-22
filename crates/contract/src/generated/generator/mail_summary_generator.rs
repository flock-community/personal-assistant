use super::super::wirespec::*;
use regex;
use super::super::model::mail_summary::MailSummary;

pub struct MailSummaryGenerator;
impl MailSummaryGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> MailSummary {
        return MailSummary { id: generator.generate(vec![path.as_slice(), vec![String::from("id")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), from: generator.generate(vec![path.as_slice(), vec![String::from("from")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), subject: generator.generate(vec![path.as_slice(), vec![String::from("subject")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), date: generator.generate(vec![path.as_slice(), vec![String::from("date")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), snippet: generator.generate(vec![path.as_slice(), vec![String::from("snippet")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
