use super::super::wirespec::*;
use regex;
use super::super::model::feature_field_kind::FeatureFieldKind;

pub struct FeatureFieldKindGenerator;
impl FeatureFieldKindGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> FeatureFieldKind {
        return FeatureFieldKind::from_label(generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldEnum { values: vec![String::from("SWITCH"), String::from("NUMBER"), String::from("CHOICE"), String::from("MULTI"), String::from("TEXT"), String::from("LONG_TEXT"), String::from("PATH"), String::from("SECRET"), String::from("FIXED"), String::from("PROSE"), String::from("LINK")], annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new(), r#type: std::any::TypeId::of::<FeatureFieldKind>() }).as_str()).expect("Unknown FeatureFieldKind");
    }
}
