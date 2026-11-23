use super::super::wirespec::*;
use regex;
use super::super::model::relation_summary::RelationSummary;
use super::super::model::relation_link::RelationLink;
use super::relation_link_generator::RelationLinkGenerator;

pub struct RelationSummaryGenerator;
impl RelationSummaryGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> RelationSummary {
        return RelationSummary { relation_id: generator.generate(vec![path.as_slice(), vec![String::from("relationId")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), name: generator.generate(vec![path.as_slice(), vec![String::from("name")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), facts: generator.generate(vec![path.as_slice(), vec![String::from("facts")].as_slice()].concat(), GeneratorFieldInteger64 { min: None, max: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), links: generator.generate(vec![path.as_slice(), vec![String::from("links")].as_slice()].concat(), GeneratorFieldArray { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::from([(String::from("factId"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("statement"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("relationId"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("name"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new())]), generate: Box::new(|p1| RelationLinkGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<RelationLink>() })) }) };
    }
}
