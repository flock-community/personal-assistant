use super::super::wirespec::*;
use regex;
use super::super::model::vault_source::VaultSource;

pub struct VaultSourceGenerator;
impl VaultSourceGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> VaultSource {
        return VaultSource::from_label(generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldEnum { values: vec![String::from("SAVED"), String::from("CONFIGURATION"), String::from("NONE")], annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new(), r#type: std::any::TypeId::of::<VaultSource>() }).as_str()).expect("Unknown VaultSource");
    }
}
