use super::super::wirespec::*;
use regex;
use super::super::model::approval_decision::ApprovalDecision;
use super::super::model::approval_id::ApprovalId;
use super::super::model::approval_status::ApprovalStatus;
use super::super::model::approval_choice::ApprovalChoice;
use super::approval_id_generator::ApprovalIdGenerator;
use super::approval_status_generator::ApprovalStatusGenerator;
use super::approval_choice_generator::ApprovalChoiceGenerator;

pub struct ApprovalDecisionGenerator;
impl ApprovalDecisionGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> ApprovalDecision {
        return ApprovalDecision { approval_id: generator.generate(vec![path.as_slice(), vec![String::from("approvalId")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| ApprovalIdGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<ApprovalId>() }), status: generator.generate(vec![path.as_slice(), vec![String::from("status")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| ApprovalStatusGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<ApprovalStatus>() }), choice: generator.generate(vec![path.as_slice(), vec![String::from("choice")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p1| ApprovalChoiceGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<ApprovalChoice>() })) }), reason: generator.generate(vec![path.as_slice(), vec![String::from("reason")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
