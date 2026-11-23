use super::super::wirespec::*;
use regex;
use super::super::model::transcription_settings::TranscriptionSettings;

pub struct TranscriptionSettingsGenerator;
impl TranscriptionSettingsGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> TranscriptionSettings {
        return TranscriptionSettings { enabled: generator.generate(vec![path.as_slice(), vec![String::from("enabled")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), model: generator.generate(vec![path.as_slice(), vec![String::from("model")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), idle_minutes: generator.generate(vec![path.as_slice(), vec![String::from("idleMinutes")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldInteger64 { min: None, max: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
