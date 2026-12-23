use super::super::wirespec::*;
use regex;
use super::super::model::user_role::UserRole;

pub struct UserRoleGenerator;
impl UserRoleGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> UserRole {
        return UserRole::from_label(generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldEnum { values: vec![String::from("USER")], annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new(), r#type: std::any::TypeId::of::<UserRole>() }).as_str()).expect("Unknown UserRole");
    }
}
