use super::super::wirespec::*;
use regex;
use super::super::model::mail_list::MailList;
use super::super::model::mail_summary::MailSummary;
use super::mail_summary_generator::MailSummaryGenerator;

pub struct MailListGenerator;
impl MailListGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> MailList {
        return MailList { configured: generator.generate(vec![path.as_slice(), vec![String::from("configured")].as_slice()].concat(), GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), messages: generator.generate(vec![path.as_slice(), vec![String::from("messages")].as_slice()].concat(), GeneratorFieldArray { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::from([(String::from("id"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("from"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("subject"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("date"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("snippet"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new())]), generate: Box::new(|p1| MailSummaryGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<MailSummary>() })) }), next: generator.generate(vec![path.as_slice(), vec![String::from("next")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), capped: generator.generate(vec![path.as_slice(), vec![String::from("capped")].as_slice()].concat(), GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
