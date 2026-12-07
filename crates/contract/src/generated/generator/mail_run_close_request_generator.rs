use super::super::wirespec::*;
use regex;
use super::super::model::mail_run_close_request::MailRunCloseRequest;
use super::super::model::mail_run_close::MailRunClose;
use super::mail_run_close_generator::MailRunCloseGenerator;

pub struct MailRunCloseRequestGenerator;
impl MailRunCloseRequestGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> MailRunCloseRequest {
        return MailRunCloseRequest { closed: generator.generate(vec![path.as_slice(), vec![String::from("closed")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| MailRunCloseGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<MailRunClose>() }) };
    }
}
