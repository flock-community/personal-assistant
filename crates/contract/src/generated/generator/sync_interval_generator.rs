use super::super::wirespec::*;
use regex;
use super::super::model::sync_interval::SyncInterval;

pub struct SyncIntervalGenerator;
impl SyncIntervalGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> SyncInterval {
        return SyncInterval { value: generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldInteger64 { min: Some(1_i64), max: Some(1440_i64), annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
