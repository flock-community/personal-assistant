use super::super::wirespec::*;
use regex;
use super::super::model::feature_problem::FeatureProblem;
use super::super::model::feature_question::FeatureQuestion;
use super::feature_question_generator::FeatureQuestionGenerator;

pub struct FeatureProblemGenerator;
impl FeatureProblemGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> FeatureProblem {
        return FeatureProblem { code: generator.generate(vec![path.as_slice(), vec![String::from("code")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), description: generator.generate(vec![path.as_slice(), vec![String::from("description")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), question: generator.generate(vec![path.as_slice(), vec![String::from("question")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::from([(String::from("key"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("text"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("options"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new())]), generate: Box::new(|p1| FeatureQuestionGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<FeatureQuestion>() })) }) };
    }
}
