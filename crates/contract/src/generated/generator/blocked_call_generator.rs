use super::super::wirespec::*;
use regex;
use super::super::model::blocked_call::BlockedCall;
use super::super::model::blocked_kind::BlockedKind;
use super::super::model::session_id::SessionId;
use super::super::model::instant::Instant;
use super::blocked_kind_generator::BlockedKindGenerator;
use super::session_id_generator::SessionIdGenerator;
use super::instant_generator::InstantGenerator;

pub struct BlockedCallGenerator;
impl BlockedCallGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> BlockedCall {
        return BlockedCall { kind: generator.generate(vec![path.as_slice(), vec![String::from("kind")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| BlockedKindGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<BlockedKind>() }), target: generator.generate(vec![path.as_slice(), vec![String::from("target")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), arguments: generator.generate(vec![path.as_slice(), vec![String::from("arguments")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), session_id: generator.generate(vec![path.as_slice(), vec![String::from("sessionId")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p1| SessionIdGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<SessionId>() })) }), blocked_at: generator.generate(vec![path.as_slice(), vec![String::from("blockedAt")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| InstantGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<Instant>() }) };
    }
}
