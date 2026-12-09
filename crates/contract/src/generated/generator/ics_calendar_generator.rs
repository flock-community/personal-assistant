use super::super::wirespec::*;
use regex;
use super::super::model::ics_calendar::IcsCalendar;

pub struct IcsCalendarGenerator;
impl IcsCalendarGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> IcsCalendar {
        return IcsCalendar { id: generator.generate(vec![path.as_slice(), vec![String::from("id")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), name: generator.generate(vec![path.as_slice(), vec![String::from("name")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
