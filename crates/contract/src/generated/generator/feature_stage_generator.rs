use super::super::wirespec::*;
use regex;
use super::super::model::feature_stage::FeatureStage;

pub struct FeatureStageGenerator;
impl FeatureStageGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> FeatureStage {
        return FeatureStage::from_label(generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldEnum { values: vec![String::from("NOT_INSTALLED"), String::from("INSTALLING"), String::from("NOT_SET_UP"), String::from("READY")], annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new(), r#type: std::any::TypeId::of::<FeatureStage>() }).as_str()).expect("Unknown FeatureStage");
    }
}
