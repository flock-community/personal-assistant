use super::super::wirespec::*;
use regex;
use super::super::model::approval_request::ApprovalRequest;
use super::super::model::approval_id::ApprovalId;
use super::super::model::session_id::SessionId;
use super::super::model::tool_kind::ToolKind;
use super::super::model::approval_choice::ApprovalChoice;
use super::super::model::instant::Instant;
use super::approval_id_generator::ApprovalIdGenerator;
use super::session_id_generator::SessionIdGenerator;
use super::tool_kind_generator::ToolKindGenerator;
use super::approval_choice_generator::ApprovalChoiceGenerator;
use super::instant_generator::InstantGenerator;

pub struct ApprovalRequestGenerator;
impl ApprovalRequestGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> ApprovalRequest {
        return ApprovalRequest { approval_id: generator.generate(vec![path.as_slice(), vec![String::from("approvalId")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| ApprovalIdGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<ApprovalId>() }), session_id: generator.generate(vec![path.as_slice(), vec![String::from("sessionId")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| SessionIdGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<SessionId>() }), connector: generator.generate(vec![path.as_slice(), vec![String::from("connector")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), tool: generator.generate(vec![path.as_slice(), vec![String::from("tool")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), kind: generator.generate(vec![path.as_slice(), vec![String::from("kind")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| ToolKindGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<ToolKind>() }), arguments: generator.generate(vec![path.as_slice(), vec![String::from("arguments")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), diff: generator.generate(vec![path.as_slice(), vec![String::from("diff")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), offered: generator.generate(vec![path.as_slice(), vec![String::from("offered")].as_slice()].concat(), GeneratorFieldArray { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p1| ApprovalChoiceGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<ApprovalChoice>() })) }), requested_at: generator.generate(vec![path.as_slice(), vec![String::from("requestedAt")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| InstantGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<Instant>() }) };
    }
}
