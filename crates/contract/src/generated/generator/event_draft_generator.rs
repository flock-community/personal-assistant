use super::super::wirespec::*;
use regex;
use super::super::model::event_draft::EventDraft;

pub struct EventDraftGenerator;
impl EventDraftGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> EventDraft {
        return EventDraft { calendar_id: generator.generate(vec![path.as_slice(), vec![String::from("calendarId")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), title: generator.generate(vec![path.as_slice(), vec![String::from("title")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), start: generator.generate(vec![path.as_slice(), vec![String::from("start")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), end: generator.generate(vec![path.as_slice(), vec![String::from("end")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), all_day: generator.generate(vec![path.as_slice(), vec![String::from("allDay")].as_slice()].concat(), GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), location: generator.generate(vec![path.as_slice(), vec![String::from("location")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), notes: generator.generate(vec![path.as_slice(), vec![String::from("notes")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
