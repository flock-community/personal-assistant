use super::super::wirespec::*;
use regex;
use super::super::model::connector_settings::ConnectorSettings;
use super::super::model::connector_switch::ConnectorSwitch;
use super::connector_switch_generator::ConnectorSwitchGenerator;

pub struct ConnectorSettingsGenerator;
impl ConnectorSettingsGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> ConnectorSettings {
        return ConnectorSettings { gmail: generator.generate(vec![path.as_slice(), vec![String::from("gmail")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::from([(String::from("enabled"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new())]), generate: Box::new(|p1| ConnectorSwitchGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<ConnectorSwitch>() })) }), web_search: generator.generate(vec![path.as_slice(), vec![String::from("webSearch")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::from([(String::from("enabled"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new())]), generate: Box::new(|p1| ConnectorSwitchGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<ConnectorSwitch>() })) }) };
    }
}
