use super::super::wirespec::*;
use regex;
use super::super::model::vault_setting::VaultSetting;
use super::super::model::vault_source::VaultSource;
use super::vault_source_generator::VaultSourceGenerator;

pub struct VaultSettingGenerator;
impl VaultSettingGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> VaultSetting {
        return VaultSetting { path: generator.generate(vec![path.as_slice(), vec![String::from("path")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), writable_folder: generator.generate(vec![path.as_slice(), vec![String::from("writableFolder")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), source: generator.generate(vec![path.as_slice(), vec![String::from("source")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| VaultSourceGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<VaultSource>() }), available: generator.generate(vec![path.as_slice(), vec![String::from("available")].as_slice()].concat(), GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
