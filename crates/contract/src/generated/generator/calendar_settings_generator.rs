use super::super::wirespec::*;
use regex;
use super::super::model::calendar_settings::CalendarSettings;

pub struct CalendarSettingsGenerator;
impl CalendarSettingsGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> CalendarSettings {
        return CalendarSettings { enabled: generator.generate(vec![path.as_slice(), vec![String::from("enabled")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), days: generator.generate(vec![path.as_slice(), vec![String::from("days")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldInteger64 { min: None, max: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
