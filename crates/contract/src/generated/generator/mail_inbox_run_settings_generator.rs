use super::super::wirespec::*;
use regex;
use super::super::model::mail_inbox_run_settings::MailInboxRunSettings;

pub struct MailInboxRunSettingsGenerator;
impl MailInboxRunSettingsGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> MailInboxRunSettings {
        return MailInboxRunSettings { enabled: generator.generate(vec![path.as_slice(), vec![String::from("enabled")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), max_mails: generator.generate(vec![path.as_slice(), vec![String::from("maxMails")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldInteger64 { min: None, max: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), hours: generator.generate(vec![path.as_slice(), vec![String::from("hours")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), use_notes: generator.generate(vec![path.as_slice(), vec![String::from("useNotes")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
