use super::super::wirespec::*;
use regex;
use super::super::model::role::Role;

pub struct RoleGenerator;
impl RoleGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> Role {
        return Role::from_label(generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldEnum { values: vec![String::from("USER"), String::from("ASSISTANT")], annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new(), r#type: std::any::TypeId::of::<Role>() }).as_str()).expect("Unknown Role");
    }
}
