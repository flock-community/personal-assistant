use super::super::wirespec::*;
use regex;
use super::super::model::speech_model_view::SpeechModelView;

pub struct SpeechModelViewGenerator;
impl SpeechModelViewGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> SpeechModelView {
        return SpeechModelView { name: generator.generate(vec![path.as_slice(), vec![String::from("name")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), label: generator.generate(vec![path.as_slice(), vec![String::from("label")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), bytes: generator.generate(vec![path.as_slice(), vec![String::from("bytes")].as_slice()].concat(), GeneratorFieldInteger64 { min: None, max: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), note: generator.generate(vec![path.as_slice(), vec![String::from("note")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), installed: generator.generate(vec![path.as_slice(), vec![String::from("installed")].as_slice()].concat(), GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
