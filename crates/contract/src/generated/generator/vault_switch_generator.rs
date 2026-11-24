use super::super::wirespec::*;
use regex;
use super::super::model::vault_switch::VaultSwitch;

pub struct VaultSwitchGenerator;
impl VaultSwitchGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> VaultSwitch {
        return VaultSwitch { enabled: generator.generate(vec![path.as_slice(), vec![String::from("enabled")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
