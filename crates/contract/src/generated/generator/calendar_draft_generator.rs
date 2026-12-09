use super::super::wirespec::*;
use regex;
use super::super::model::calendar_draft::CalendarDraft;

pub struct CalendarDraftGenerator;
impl CalendarDraftGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> CalendarDraft {
        return CalendarDraft { name: generator.generate(vec![path.as_slice(), vec![String::from("name")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), colour: generator.generate(vec![path.as_slice(), vec![String::from("colour")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), assistant_reads: generator.generate(vec![path.as_slice(), vec![String::from("assistantReads")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
