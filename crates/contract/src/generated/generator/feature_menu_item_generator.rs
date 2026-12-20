use super::super::wirespec::*;
use regex;
use super::super::model::feature_menu_item::FeatureMenuItem;

pub struct FeatureMenuItemGenerator;
impl FeatureMenuItemGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> FeatureMenuItem {
        return FeatureMenuItem { view: generator.generate(vec![path.as_slice(), vec![String::from("view")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), label: generator.generate(vec![path.as_slice(), vec![String::from("label")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), icon: generator.generate(vec![path.as_slice(), vec![String::from("icon")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
