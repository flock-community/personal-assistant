use super::super::wirespec::*;
use regex;
use super::super::model::session_summary::SessionSummary;
use super::super::model::session_id::SessionId;
use super::super::model::instant::Instant;
use super::session_id_generator::SessionIdGenerator;
use super::instant_generator::InstantGenerator;

pub struct SessionSummaryGenerator;
impl SessionSummaryGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> SessionSummary {
        return SessionSummary { session_id: generator.generate(vec![path.as_slice(), vec![String::from("sessionId")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| SessionIdGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<SessionId>() }), opened_at: generator.generate(vec![path.as_slice(), vec![String::from("openedAt")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| InstantGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<Instant>() }), closed_at: generator.generate(vec![path.as_slice(), vec![String::from("closedAt")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p1| InstantGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<Instant>() })) }), thread: generator.generate(vec![path.as_slice(), vec![String::from("thread")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), title: generator.generate(vec![path.as_slice(), vec![String::from("title")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), last_activity_at: generator.generate(vec![path.as_slice(), vec![String::from("lastActivityAt")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| InstantGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<Instant>() }) };
    }
}
