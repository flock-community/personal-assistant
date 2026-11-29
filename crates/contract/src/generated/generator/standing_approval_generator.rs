use super::super::wirespec::*;
use regex;
use super::super::model::standing_approval::StandingApproval;
use super::super::model::approval_id::ApprovalId;
use super::super::model::approval_origin::ApprovalOrigin;
use super::super::model::instant::Instant;
use super::approval_id_generator::ApprovalIdGenerator;
use super::approval_origin_generator::ApprovalOriginGenerator;
use super::instant_generator::InstantGenerator;

pub struct StandingApprovalGenerator;
impl StandingApprovalGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> StandingApproval {
        return StandingApproval { standing_id: generator.generate(vec![path.as_slice(), vec![String::from("standingId")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| ApprovalIdGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<ApprovalId>() }), connector: generator.generate(vec![path.as_slice(), vec![String::from("connector")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), tool: generator.generate(vec![path.as_slice(), vec![String::from("tool")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), origin: generator.generate(vec![path.as_slice(), vec![String::from("origin")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| ApprovalOriginGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<ApprovalOrigin>() }), granted_at: generator.generate(vec![path.as_slice(), vec![String::from("grantedAt")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| InstantGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<Instant>() }) };
    }
}
