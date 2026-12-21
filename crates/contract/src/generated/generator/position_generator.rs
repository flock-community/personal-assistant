use super::super::wirespec::*;
use regex;
use super::super::model::position::Position;
use super::super::model::ordinal::Ordinal;
use super::ordinal_generator::OrdinalGenerator;

pub struct PositionGenerator;
impl PositionGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> Position {
        return Position { position: generator.generate(vec![path.as_slice(), vec![String::from("position")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| OrdinalGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<Ordinal>() }) };
    }
}
