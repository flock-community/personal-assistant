use super::super::wirespec::*;
use regex;
use super::super::model::feature_action_place::FeatureActionPlace;

pub struct FeatureActionPlaceGenerator;
impl FeatureActionPlaceGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> FeatureActionPlace {
        return FeatureActionPlace::from_label(generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldEnum { values: vec![String::from("SETTINGS"), String::from("REMOVE")], annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new(), r#type: std::any::TypeId::of::<FeatureActionPlace>() }).as_str()).expect("Unknown FeatureActionPlace");
    }
}
