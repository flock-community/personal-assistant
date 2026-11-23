use super::super::wirespec::*;
use regex;
use super::super::model::position::Position;

pub struct PositionGenerator;
impl PositionGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> Position {
        return Position { position: generator.generate(vec![path.as_slice(), vec![String::from("position")].as_slice()].concat(), GeneratorFieldInteger64 { min: None, max: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
