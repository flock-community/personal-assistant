use super::super::wirespec::*;
use regex;
use super::super::model::mail_labels::MailLabels;
use super::super::model::mail_label::MailLabel;
use super::mail_label_generator::MailLabelGenerator;

pub struct MailLabelsGenerator;
impl MailLabelsGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> MailLabels {
        return MailLabels { configured: generator.generate(vec![path.as_slice(), vec![String::from("configured")].as_slice()].concat(), GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), labels: generator.generate(vec![path.as_slice(), vec![String::from("labels")].as_slice()].concat(), GeneratorFieldArray { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::from([(String::from("id"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("name"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("kind"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new())]), generate: Box::new(|p1| MailLabelGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<MailLabel>() })) }) };
    }
}
