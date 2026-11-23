use super::super::wirespec::*;
use regex;
use super::super::model::mail_verdict_view::MailVerdictView;

pub struct MailVerdictViewGenerator;
impl MailVerdictViewGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> MailVerdictView {
        return MailVerdictView { spam_or_phishing: generator.generate(vec![path.as_slice(), vec![String::from("spamOrPhishing")].as_slice()].concat(), GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), assistant_instructions: generator.generate(vec![path.as_slice(), vec![String::from("assistantInstructions")].as_slice()].concat(), GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), auth: generator.generate(vec![path.as_slice(), vec![String::from("auth")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), auth_domain: generator.generate(vec![path.as_slice(), vec![String::from("authDomain")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), reason: generator.generate(vec![path.as_slice(), vec![String::from("reason")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
