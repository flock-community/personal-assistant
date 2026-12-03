use super::super::wirespec::*;
use regex;
use super::super::model::related_pages::RelatedPages;
use super::super::model::related_page::RelatedPage;
use super::super::model::mail_sender::MailSender;
use super::related_page_generator::RelatedPageGenerator;
use super::mail_sender_generator::MailSenderGenerator;

pub struct RelatedPagesGenerator;
impl RelatedPagesGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> RelatedPages {
        return RelatedPages { pages: generator.generate(vec![path.as_slice(), vec![String::from("pages")].as_slice()].concat(), GeneratorFieldArray { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::from([(String::from("title"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("kind"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("reason"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new())]), generate: Box::new(|p1| RelatedPageGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<RelatedPage>() })) }), sender: generator.generate(vec![path.as_slice(), vec![String::from("sender")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::from([(String::from("address"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("relationId"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("name"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("unconfirmed"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new())]), generate: Box::new(|p0| MailSenderGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<MailSender>() }) };
    }
}
