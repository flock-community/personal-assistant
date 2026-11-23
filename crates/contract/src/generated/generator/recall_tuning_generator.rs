use super::super::wirespec::*;
use regex;
use super::super::model::recall_tuning::RecallTuning;

pub struct RecallTuningGenerator;
impl RecallTuningGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> RecallTuning {
        return RecallTuning { limit: generator.generate(vec![path.as_slice(), vec![String::from("limit")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldInteger64 { min: None, max: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), min_score: generator.generate(vec![path.as_slice(), vec![String::from("minScore")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldNumber64 { min: None, max: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), max_distance: generator.generate(vec![path.as_slice(), vec![String::from("maxDistance")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldNumber64 { min: None, max: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), window_turns: generator.generate(vec![path.as_slice(), vec![String::from("windowTurns")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldInteger64 { min: None, max: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
