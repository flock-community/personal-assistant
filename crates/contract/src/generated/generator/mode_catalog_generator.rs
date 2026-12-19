use super::super::wirespec::*;
use regex;
use super::super::model::mode_catalog::ModeCatalog;
use super::super::model::mode_definition::ModeDefinition;
use super::mode_definition_generator::ModeDefinitionGenerator;

pub struct ModeCatalogGenerator;
impl ModeCatalogGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> ModeCatalog {
        return ModeCatalog { modes: generator.generate(vec![path.as_slice(), vec![String::from("modes")].as_slice()].concat(), GeneratorFieldArray { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::from([(String::from("id"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("name"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("symbol"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("description"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("command"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("prompt"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("retired"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("builtIn"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new())]), generate: Box::new(|p1| ModeDefinitionGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<ModeDefinition>() })) }), session_default: generator.generate(vec![path.as_slice(), vec![String::from("sessionDefault")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), voice_note_default: generator.generate(vec![path.as_slice(), vec![String::from("voiceNoteDefault")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), prompt_limit: generator.generate(vec![path.as_slice(), vec![String::from("promptLimit")].as_slice()].concat(), GeneratorFieldInteger64 { min: None, max: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
