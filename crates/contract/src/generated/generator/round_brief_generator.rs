use super::super::wirespec::*;
use regex;
use super::super::model::round_brief::RoundBrief;
use super::super::model::instant::Instant;
use super::instant_generator::InstantGenerator;

pub struct RoundBriefGenerator;
impl RoundBriefGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> RoundBrief {
        return RoundBrief { written_at: generator.generate(vec![path.as_slice(), vec![String::from("writtenAt")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| InstantGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<Instant>() }), text: generator.generate(vec![path.as_slice(), vec![String::from("text")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), from_mail: generator.generate(vec![path.as_slice(), vec![String::from("fromMail")].as_slice()].concat(), GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), current: generator.generate(vec![path.as_slice(), vec![String::from("current")].as_slice()].concat(), GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
