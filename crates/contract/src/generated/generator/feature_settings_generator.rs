use super::super::wirespec::*;
use regex;
use super::super::model::feature_settings::FeatureSettings;
use super::super::model::feature_field_input::FeatureFieldInput;
use super::feature_field_input_generator::FeatureFieldInputGenerator;

pub struct FeatureSettingsGenerator;
impl FeatureSettingsGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> FeatureSettings {
        return FeatureSettings { values: generator.generate(vec![path.as_slice(), vec![String::from("values")].as_slice()].concat(), GeneratorFieldArray { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::from([(String::from("key"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("value"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("values"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new())]), generate: Box::new(|p1| FeatureFieldInputGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<FeatureFieldInput>() })) }) };
    }
}
