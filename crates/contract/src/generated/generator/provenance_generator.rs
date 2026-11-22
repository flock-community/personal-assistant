use super::super::wirespec::*;
use regex;
use super::super::model::provenance::Provenance;

pub struct ProvenanceGenerator;
impl ProvenanceGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> Provenance {
        return Provenance::from_label(generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldEnum { values: vec![String::from("ASSERTED"), String::from("INFERRED"), String::from("CONFIRMED")], annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new(), r#type: std::any::TypeId::of::<Provenance>() }).as_str()).expect("Unknown Provenance");
    }
}
