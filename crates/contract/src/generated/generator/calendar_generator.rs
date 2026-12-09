use super::super::wirespec::*;
use regex;
use super::super::model::calendar::Calendar;
use super::super::model::calendar_event::CalendarEvent;
use super::calendar_event_generator::CalendarEventGenerator;

pub struct CalendarGenerator;
impl CalendarGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> Calendar {
        return Calendar { configured: generator.generate(vec![path.as_slice(), vec![String::from("configured")].as_slice()].concat(), GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), events: generator.generate(vec![path.as_slice(), vec![String::from("events")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldArray { generate: Box::new(|p1| generator.generate(p1, GeneratorFieldShape { annotations: std::collections::HashMap::from([(String::from("id"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("calendarId"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("title"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("start"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("end"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("allDay"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("location"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("notes"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("writable"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("attendees"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new())]), generate: Box::new(|p2| CalendarEventGenerator::generate(generator, p2)), r#type: std::any::TypeId::of::<CalendarEvent>() })) })) }) };
    }
}
