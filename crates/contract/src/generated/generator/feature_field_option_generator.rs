use super::super::wirespec::*;
use regex;
use super::super::model::feature_field_option::FeatureFieldOption;

pub struct FeatureFieldOptionGenerator;
impl FeatureFieldOptionGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> FeatureFieldOption {
        return FeatureFieldOption { value: generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), label: generator.generate(vec![path.as_slice(), vec![String::from("label")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), meta: generator.generate(vec![path.as_slice(), vec![String::from("meta")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), note: generator.generate(vec![path.as_slice(), vec![String::from("note")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
