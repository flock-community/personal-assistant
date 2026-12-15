use super::super::wirespec::*;
use regex;
use super::super::model::feature_field_condition::FeatureFieldCondition;

pub struct FeatureFieldConditionGenerator;
impl FeatureFieldConditionGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> FeatureFieldCondition {
        return FeatureFieldCondition { key: generator.generate(vec![path.as_slice(), vec![String::from("key")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), values: generator.generate(vec![path.as_slice(), vec![String::from("values")].as_slice()].concat(), GeneratorFieldArray { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
