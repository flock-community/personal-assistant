use super::super::wirespec::*;
use regex;
use super::super::model::ics_calendar_draft::IcsCalendarDraft;

pub struct IcsCalendarDraftGenerator;
impl IcsCalendarDraftGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> IcsCalendarDraft {
        return IcsCalendarDraft { name: generator.generate(vec![path.as_slice(), vec![String::from("name")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), address: generator.generate(vec![path.as_slice(), vec![String::from("address")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
