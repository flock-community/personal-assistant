use super::super::wirespec::*;
use regex;
use super::super::model::feature_reach::FeatureReach;

pub struct FeatureReachGenerator;
impl FeatureReachGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> FeatureReach {
        return FeatureReach { kind: generator.generate(vec![path.as_slice(), vec![String::from("kind")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), text: generator.generate(vec![path.as_slice(), vec![String::from("text")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
