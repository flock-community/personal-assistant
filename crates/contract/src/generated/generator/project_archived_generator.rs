use super::super::wirespec::*;
use regex;
use super::super::model::project_archived::ProjectArchived;

pub struct ProjectArchivedGenerator;
impl ProjectArchivedGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> ProjectArchived {
        return ProjectArchived { archived: generator.generate(vec![path.as_slice(), vec![String::from("archived")].as_slice()].concat(), GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
