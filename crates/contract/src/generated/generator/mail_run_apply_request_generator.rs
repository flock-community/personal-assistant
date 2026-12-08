use super::super::wirespec::*;
use regex;
use super::super::model::mail_run_apply_request::MailRunApplyRequest;
use super::super::model::mail_run_apply_task::MailRunApplyTask;
use super::mail_run_apply_task_generator::MailRunApplyTaskGenerator;

pub struct MailRunApplyRequestGenerator;
impl MailRunApplyRequestGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> MailRunApplyRequest {
        return MailRunApplyRequest { tasks: generator.generate(vec![path.as_slice(), vec![String::from("tasks")].as_slice()].concat(), GeneratorFieldArray { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::from([(String::from("act"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("title"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("due"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new())]), generate: Box::new(|p1| MailRunApplyTaskGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<MailRunApplyTask>() })) }) };
    }
}
