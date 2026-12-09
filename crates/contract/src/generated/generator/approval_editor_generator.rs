use super::super::wirespec::*;
use regex;
use super::super::model::approval_editor::ApprovalEditor;

pub struct ApprovalEditorGenerator;
impl ApprovalEditorGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> ApprovalEditor {
        return ApprovalEditor { data: generator.generate(vec![path.as_slice(), vec![String::from("data")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
