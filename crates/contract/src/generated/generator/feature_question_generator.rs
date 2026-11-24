use super::super::wirespec::*;
use regex;
use super::super::model::feature_question::FeatureQuestion;
use super::super::model::feature_field_option::FeatureFieldOption;
use super::feature_field_option_generator::FeatureFieldOptionGenerator;

pub struct FeatureQuestionGenerator;
impl FeatureQuestionGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> FeatureQuestion {
        return FeatureQuestion { key: generator.generate(vec![path.as_slice(), vec![String::from("key")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), text: generator.generate(vec![path.as_slice(), vec![String::from("text")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), options: generator.generate(vec![path.as_slice(), vec![String::from("options")].as_slice()].concat(), GeneratorFieldArray { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::from([(String::from("value"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("label"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("meta"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("note"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new())]), generate: Box::new(|p1| FeatureFieldOptionGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<FeatureFieldOption>() })) }) };
    }
}
