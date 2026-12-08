use super::super::wirespec::*;
use regex;
use super::super::model::mail_run_apply_task::MailRunApplyTask;
use super::super::model::mail_proposal_act::MailProposalAct;
use super::mail_proposal_act_generator::MailProposalActGenerator;

pub struct MailRunApplyTaskGenerator;
impl MailRunApplyTaskGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> MailRunApplyTask {
        return MailRunApplyTask { act: generator.generate(vec![path.as_slice(), vec![String::from("act")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| MailProposalActGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<MailProposalAct>() }), title: generator.generate(vec![path.as_slice(), vec![String::from("title")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), due: generator.generate(vec![path.as_slice(), vec![String::from("due")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
