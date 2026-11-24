use super::super::wirespec::*;
use regex;
use super::super::model::feature_action_request::FeatureActionRequest;

pub struct FeatureActionRequestGenerator;
impl FeatureActionRequestGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> FeatureActionRequest {
        return FeatureActionRequest { argument: generator.generate(vec![path.as_slice(), vec![String::from("argument")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
