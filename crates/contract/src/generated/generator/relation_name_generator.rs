use super::super::wirespec::*;
use regex;
use super::super::model::relation_name::RelationName;

pub struct RelationNameGenerator;
impl RelationNameGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> RelationName {
        return RelationName { name: generator.generate(vec![path.as_slice(), vec![String::from("name")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
