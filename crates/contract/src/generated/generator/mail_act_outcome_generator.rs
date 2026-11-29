use super::super::wirespec::*;
use regex;
use super::super::model::mail_act_outcome::MailActOutcome;
use super::super::model::mail_act_status::MailActStatus;
use super::super::model::approval_choice::ApprovalChoice;
use super::super::model::always_withheld::AlwaysWithheld;
use super::mail_act_status_generator::MailActStatusGenerator;
use super::approval_choice_generator::ApprovalChoiceGenerator;
use super::always_withheld_generator::AlwaysWithheldGenerator;

pub struct MailActOutcomeGenerator;
impl MailActOutcomeGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> MailActOutcome {
        return MailActOutcome { status: generator.generate(vec![path.as_slice(), vec![String::from("status")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| MailActStatusGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<MailActStatus>() }), connector: generator.generate(vec![path.as_slice(), vec![String::from("connector")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), tool: generator.generate(vec![path.as_slice(), vec![String::from("tool")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), arguments: generator.generate(vec![path.as_slice(), vec![String::from("arguments")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), offered: generator.generate(vec![path.as_slice(), vec![String::from("offered")].as_slice()].concat(), GeneratorFieldArray { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p1| ApprovalChoiceGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<ApprovalChoice>() })) }), always_withheld: generator.generate(vec![path.as_slice(), vec![String::from("alwaysWithheld")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p1| AlwaysWithheldGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<AlwaysWithheld>() })) }) };
    }
}
