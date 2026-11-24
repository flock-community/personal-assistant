use super::super::wirespec::*;
use regex;
use super::super::model::feature_media::FeatureMedia;

pub struct FeatureMediaGenerator;
impl FeatureMediaGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> FeatureMedia {
        return FeatureMedia { name: generator.generate(vec![path.as_slice(), vec![String::from("name")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), caption: generator.generate(vec![path.as_slice(), vec![String::from("caption")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
