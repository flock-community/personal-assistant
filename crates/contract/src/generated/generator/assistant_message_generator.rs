use super::super::wirespec::*;
use regex;
use super::super::model::assistant_message::AssistantMessage;
use super::super::model::assistant_role::AssistantRole;
use super::super::model::message_id::MessageId;
use super::super::model::instant::Instant;
use super::super::model::recalled_fact::RecalledFact;
use super::super::model::link::Link;
use super::assistant_role_generator::AssistantRoleGenerator;
use super::message_id_generator::MessageIdGenerator;
use super::instant_generator::InstantGenerator;
use super::recalled_fact_generator::RecalledFactGenerator;
use super::link_generator::LinkGenerator;

pub struct AssistantMessageGenerator;
impl AssistantMessageGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> AssistantMessage {
        return AssistantMessage { role: generator.generate(vec![path.as_slice(), vec![String::from("role")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| AssistantRoleGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<AssistantRole>() }), message_id: generator.generate(vec![path.as_slice(), vec![String::from("messageId")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| MessageIdGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<MessageId>() }), authored_at: generator.generate(vec![path.as_slice(), vec![String::from("authoredAt")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| InstantGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<Instant>() }), text: generator.generate(vec![path.as_slice(), vec![String::from("text")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), answers: generator.generate(vec![path.as_slice(), vec![String::from("answers")].as_slice()].concat(), GeneratorFieldArray { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p1| MessageIdGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<MessageId>() })) }), recalled: generator.generate(vec![path.as_slice(), vec![String::from("recalled")].as_slice()].concat(), GeneratorFieldArray { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::from([(String::from("validFrom"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("statement"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new())]), generate: Box::new(|p1| RecalledFactGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<RecalledFact>() })) }), links: generator.generate(vec![path.as_slice(), vec![String::from("links")].as_slice()].concat(), GeneratorFieldArray { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::from([(String::from("kind"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("id"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("title"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new())]), generate: Box::new(|p1| LinkGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<Link>() })) }) };
    }
}
