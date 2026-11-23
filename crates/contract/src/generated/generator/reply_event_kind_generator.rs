use super::super::wirespec::*;
use regex;
use super::super::model::reply_event_kind::ReplyEventKind;

pub struct ReplyEventKindGenerator;
impl ReplyEventKindGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> ReplyEventKind {
        return ReplyEventKind::from_label(generator.generate(vec![path.as_slice(), vec![String::from("value")].as_slice()].concat(), GeneratorFieldEnum { values: vec![String::from("SNAPSHOT"), String::from("DELTA"), String::from("DONE"), String::from("FAILED"), String::from("APPROVAL_NEEDED")], annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new(), r#type: std::any::TypeId::of::<ReplyEventKind>() }).as_str()).expect("Unknown ReplyEventKind");
    }
}
