use super::super::wirespec::*;
use regex;
use super::super::model::mail_run_inform_request::MailRunInformRequest;
use super::super::model::approval_choice::ApprovalChoice;
use super::approval_choice_generator::ApprovalChoiceGenerator;

pub struct MailRunInformRequestGenerator;
impl MailRunInformRequestGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> MailRunInformRequest {
        return MailRunInformRequest { note: generator.generate(vec![path.as_slice(), vec![String::from("note")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), text: generator.generate(vec![path.as_slice(), vec![String::from("text")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), choice: generator.generate(vec![path.as_slice(), vec![String::from("choice")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p1| ApprovalChoiceGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<ApprovalChoice>() })) }) };
    }
}
