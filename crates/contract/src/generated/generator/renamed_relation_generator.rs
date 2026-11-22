use super::super::wirespec::*;
use regex;
use super::super::model::renamed_relation::RenamedRelation;

pub struct RenamedRelationGenerator;
impl RenamedRelationGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> RenamedRelation {
        return RenamedRelation { relation_id: generator.generate(vec![path.as_slice(), vec![String::from("relationId")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), name: generator.generate(vec![path.as_slice(), vec![String::from("name")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
