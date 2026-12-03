use super::super::wirespec::*;
use regex;
use super::super::model::feature_switch::FeatureSwitch;

pub struct FeatureSwitchGenerator;
impl FeatureSwitchGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> FeatureSwitch {
        return FeatureSwitch { on: generator.generate(vec![path.as_slice(), vec![String::from("on")].as_slice()].concat(), GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), confirmed: generator.generate(vec![path.as_slice(), vec![String::from("confirmed")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
