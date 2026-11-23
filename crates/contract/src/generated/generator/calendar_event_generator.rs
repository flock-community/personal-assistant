use super::super::wirespec::*;
use regex;
use super::super::model::calendar_event::CalendarEvent;
use super::super::model::instant::Instant;
use super::instant_generator::InstantGenerator;

pub struct CalendarEventGenerator;
impl CalendarEventGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> CalendarEvent {
        return CalendarEvent { title: generator.generate(vec![path.as_slice(), vec![String::from("title")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), start: generator.generate(vec![path.as_slice(), vec![String::from("start")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| InstantGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<Instant>() }), end: generator.generate(vec![path.as_slice(), vec![String::from("end")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| InstantGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<Instant>() }), all_day: generator.generate(vec![path.as_slice(), vec![String::from("allDay")].as_slice()].concat(), GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), location: generator.generate(vec![path.as_slice(), vec![String::from("location")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
