use super::super::wirespec::*;
use regex;
use super::super::model::feature_group::FeatureGroup;

pub struct FeatureGroupGenerator;
impl FeatureGroupGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> FeatureGroup {
        return FeatureGroup::from_label(generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldEnum { values: vec![String::from("CONNECTORS"), String::from("VOICE"), String::from("LOCAL")], annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new(), r#type: std::any::TypeId::of::<FeatureGroup>() }).as_str()).expect("Unknown FeatureGroup");
    }
}
