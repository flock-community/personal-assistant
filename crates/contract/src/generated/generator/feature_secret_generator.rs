use super::super::wirespec::*;
use regex;
use super::super::model::feature_secret::FeatureSecret;

pub struct FeatureSecretGenerator;
impl FeatureSecretGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> FeatureSecret {
        return FeatureSecret { value: generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
