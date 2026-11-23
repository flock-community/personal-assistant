use super::super::wirespec::*;
use regex;
use super::super::model::round_outcome::RoundOutcome;

pub struct RoundOutcomeGenerator;
impl RoundOutcomeGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> RoundOutcome {
        return RoundOutcome::from_label(generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldEnum { values: vec![String::from("BRIEFED"), String::from("NOTHING"), String::from("UNCHANGED"), String::from("YIELDED"), String::from("EXPIRED"), String::from("FAILED")], annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new(), r#type: std::any::TypeId::of::<RoundOutcome>() }).as_str()).expect("Unknown RoundOutcome");
    }
}
