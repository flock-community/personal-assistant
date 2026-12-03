use super::super::wirespec::*;
use regex;
use super::super::model::sync_settings::SyncSettings;

pub struct SyncSettingsGenerator;
impl SyncSettingsGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> SyncSettings {
        return SyncSettings { keep_all: generator.generate(vec![path.as_slice(), vec![String::from("keepAll")].as_slice()].concat(), GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), project_ids: generator.generate(vec![path.as_slice(), vec![String::from("projectIds")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldArray { generate: Box::new(|p1| generator.generate(p1, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) })) }), interval_minutes: generator.generate(vec![path.as_slice(), vec![String::from("intervalMinutes")].as_slice()].concat(), GeneratorFieldInteger64 { min: None, max: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), unkept: generator.generate(vec![path.as_slice(), vec![String::from("unkept")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
