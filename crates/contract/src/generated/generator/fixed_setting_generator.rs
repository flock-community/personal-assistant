use super::super::wirespec::*;
use regex;
use super::super::model::fixed_setting::FixedSetting;

pub struct FixedSettingGenerator;
impl FixedSettingGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> FixedSetting {
        return FixedSetting { key: generator.generate(vec![path.as_slice(), vec![String::from("key")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), value: generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
