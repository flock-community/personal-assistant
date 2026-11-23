use super::super::wirespec::*;
use regex;
use super::super::model::inference_settings::InferenceSettings;

pub struct InferenceSettingsGenerator;
impl InferenceSettingsGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> InferenceSettings {
        return InferenceSettings { enable_thinking: generator.generate(vec![path.as_slice(), vec![String::from("enableThinking")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
