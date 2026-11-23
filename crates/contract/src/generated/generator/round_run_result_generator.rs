use super::super::wirespec::*;
use regex;
use super::super::model::round_run_result::RoundRunResult;
use super::super::model::round::Round;
use super::round_generator::RoundGenerator;

pub struct RoundRunResultGenerator;
impl RoundRunResultGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> RoundRunResult {
        return RoundRunResult { ran: generator.generate(vec![path.as_slice(), vec![String::from("ran")].as_slice()].concat(), GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), round: generator.generate(vec![path.as_slice(), vec![String::from("round")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::from([(String::from("id"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("startedAt"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("endedAt"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("outcome"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("notes"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("tasks"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("events"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("mails"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("model"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new())]), generate: Box::new(|p1| RoundGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<Round>() })) }), skipped: generator.generate(vec![path.as_slice(), vec![String::from("skipped")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
