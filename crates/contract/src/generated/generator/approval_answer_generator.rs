use super::super::wirespec::*;
use regex;
use super::super::model::approval_answer::ApprovalAnswer;
use super::super::model::approval_choice::ApprovalChoice;
use super::approval_choice_generator::ApprovalChoiceGenerator;

pub struct ApprovalAnswerGenerator;
impl ApprovalAnswerGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> ApprovalAnswer {
        return ApprovalAnswer { choice: generator.generate(vec![path.as_slice(), vec![String::from("choice")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| ApprovalChoiceGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<ApprovalChoice>() }), reason: generator.generate(vec![path.as_slice(), vec![String::from("reason")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), arguments: generator.generate(vec![path.as_slice(), vec![String::from("arguments")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
