use super::super::wirespec::*;
use regex;
use super::super::model::mail_assist::MailAssist;
use super::super::model::mail_verdict_view::MailVerdictView;
use super::super::model::mail_draft::MailDraft;
use super::super::model::mail_proposal::MailProposal;
use super::mail_verdict_view_generator::MailVerdictViewGenerator;
use super::mail_draft_generator::MailDraftGenerator;
use super::mail_proposal_generator::MailProposalGenerator;

pub struct MailAssistGenerator;
impl MailAssistGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> MailAssist {
        return MailAssist { summary: generator.generate(vec![path.as_slice(), vec![String::from("summary")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), verdict: generator.generate(vec![path.as_slice(), vec![String::from("verdict")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::from([(String::from("spamOrPhishing"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("assistantInstructions"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("auth"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("authDomain"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("reason"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new())]), generate: Box::new(|p1| MailVerdictViewGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<MailVerdictView>() })) }), draft: generator.generate(vec![path.as_slice(), vec![String::from("draft")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::from([(String::from("body"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("keptUntil"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new())]), generate: Box::new(|p1| MailDraftGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<MailDraft>() })) }), proposal: generator.generate(vec![path.as_slice(), vec![String::from("proposal")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::from([(String::from("act"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("reason"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new())]), generate: Box::new(|p1| MailProposalGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<MailProposal>() })) }) };
    }
}
