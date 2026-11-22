use super::super::wirespec::*;
use regex;
use super::super::model::relation_link::RelationLink;

pub struct RelationLinkGenerator;
impl RelationLinkGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> RelationLink {
        return RelationLink { fact_id: generator.generate(vec![path.as_slice(), vec![String::from("factId")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), statement: generator.generate(vec![path.as_slice(), vec![String::from("statement")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), relation_id: generator.generate(vec![path.as_slice(), vec![String::from("relationId")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), name: generator.generate(vec![path.as_slice(), vec![String::from("name")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
