use super::super::wirespec::*;
use regex;
use super::super::model::mail_proposal_act::MailProposalAct;

pub struct MailProposalActGenerator;
impl MailProposalActGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> MailProposalAct {
        return MailProposalAct::from_label(generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldEnum { values: vec![String::from("ARCHIVE"), String::from("REPLY"), String::from("TASK"), String::from("KEEP"), String::from("WAITING_FOR"), String::from("UNSUBSCRIBE"), String::from("INFORM")], annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new(), r#type: std::any::TypeId::of::<MailProposalAct>() }).as_str()).expect("Unknown MailProposalAct");
    }
}
