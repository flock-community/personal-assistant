use super::super::wirespec::*;
use regex;
use super::super::model::place_settings::PlaceSettings;

pub struct PlaceSettingsGenerator;
impl PlaceSettingsGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> PlaceSettings {
        return PlaceSettings { location: generator.generate(vec![path.as_slice(), vec![String::from("location")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), zone: generator.generate(vec![path.as_slice(), vec![String::from("zone")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
