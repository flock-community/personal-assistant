use super::super::wirespec::*;
use regex;
use super::super::model::sync_project::SyncProject;

pub struct SyncProjectGenerator;
impl SyncProjectGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> SyncProject {
        return SyncProject { project_id: generator.generate(vec![path.as_slice(), vec![String::from("projectId")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), name: generator.generate(vec![path.as_slice(), vec![String::from("name")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), chosen: generator.generate(vec![path.as_slice(), vec![String::from("chosen")].as_slice()].concat(), GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
