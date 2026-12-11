use super::super::wirespec::*;
use regex;
use super::super::model::always_withheld::AlwaysWithheld;

pub struct AlwaysWithheldGenerator;
impl AlwaysWithheldGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> AlwaysWithheld {
        return AlwaysWithheld::from_label(generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldEnum { values: vec![String::from("FLAGGED"), String::from("UNCHECKED"), String::from("NEVER")], annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new(), r#type: std::any::TypeId::of::<AlwaysWithheld>() }).as_str()).expect("Unknown AlwaysWithheld");
    }
}
