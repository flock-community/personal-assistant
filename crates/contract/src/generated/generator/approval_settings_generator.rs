use super::super::wirespec::*;
use regex;
use super::super::model::approval_settings::ApprovalSettings;

pub struct ApprovalSettingsGenerator;
impl ApprovalSettingsGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> ApprovalSettings {
        return ApprovalSettings { auto_mode: generator.generate(vec![path.as_slice(), vec![String::from("autoMode")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
