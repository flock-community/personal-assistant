use super::super::wirespec::*;
use regex;
use super::super::model::recalled_fact::RecalledFact;
use super::super::model::instant::Instant;
use super::instant_generator::InstantGenerator;

pub struct RecalledFactGenerator;
impl RecalledFactGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> RecalledFact {
        return RecalledFact { valid_from: generator.generate(vec![path.as_slice(), vec![String::from("validFrom")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| InstantGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<Instant>() }), statement: generator.generate(vec![path.as_slice(), vec![String::from("statement")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
