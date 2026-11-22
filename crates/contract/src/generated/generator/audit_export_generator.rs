use super::super::wirespec::*;
use regex;
use super::super::model::audit_export::AuditExport;
use super::super::model::audit_page::AuditPage;
use super::audit_page_generator::AuditPageGenerator;

pub struct AuditExportGenerator;
impl AuditExportGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> AuditExport {
        return AuditExport { pages: generator.generate(vec![path.as_slice(), vec![String::from("pages")].as_slice()].concat(), GeneratorFieldArray { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::from([(String::from("path"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("title"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("markdown"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new())]), generate: Box::new(|p1| AuditPageGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<AuditPage>() })) }) };
    }
}
