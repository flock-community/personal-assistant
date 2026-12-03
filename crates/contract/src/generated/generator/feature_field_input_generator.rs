use super::super::wirespec::*;
use regex;
use super::super::model::feature_field_input::FeatureFieldInput;

pub struct FeatureFieldInputGenerator;
impl FeatureFieldInputGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> FeatureFieldInput {
        return FeatureFieldInput { key: generator.generate(vec![path.as_slice(), vec![String::from("key")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), value: generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), values: generator.generate(vec![path.as_slice(), vec![String::from("values")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldArray { generate: Box::new(|p1| generator.generate(p1, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) })) }) };
    }
}
