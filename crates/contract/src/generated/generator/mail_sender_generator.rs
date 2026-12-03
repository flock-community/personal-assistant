use super::super::wirespec::*;
use regex;
use super::super::model::mail_sender::MailSender;

pub struct MailSenderGenerator;
impl MailSenderGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> MailSender {
        return MailSender { address: generator.generate(vec![path.as_slice(), vec![String::from("address")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), relation_id: generator.generate(vec![path.as_slice(), vec![String::from("relationId")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), name: generator.generate(vec![path.as_slice(), vec![String::from("name")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), unconfirmed: generator.generate(vec![path.as_slice(), vec![String::from("unconfirmed")].as_slice()].concat(), GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
