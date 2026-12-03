use super::super::wirespec::*;
use regex;
use super::super::model::mode_catalog_input::ModeCatalogInput;
use super::super::model::mode_input::ModeInput;
use super::mode_input_generator::ModeInputGenerator;

pub struct ModeCatalogInputGenerator;
impl ModeCatalogInputGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> ModeCatalogInput {
        return ModeCatalogInput { modes: generator.generate(vec![path.as_slice(), vec![String::from("modes")].as_slice()].concat(), GeneratorFieldArray { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::from([(String::from("id"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("name"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("symbol"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("description"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("command"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("prompt"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("retired"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new())]), generate: Box::new(|p1| ModeInputGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<ModeInput>() })) }), session_default: generator.generate(vec![path.as_slice(), vec![String::from("sessionDefault")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), voice_note_default: generator.generate(vec![path.as_slice(), vec![String::from("voiceNoteDefault")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
