use super::super::wirespec::*;
use regex;
use super::super::model::context_part_switches::ContextPartSwitches;

pub struct ContextPartSwitchesGenerator;
impl ContextPartSwitchesGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> ContextPartSwitches {
        return ContextPartSwitches { backstory: generator.generate(vec![path.as_slice(), vec![String::from("backstory")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), recalled: generator.generate(vec![path.as_slice(), vec![String::from("recalled")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), session_state: generator.generate(vec![path.as_slice(), vec![String::from("sessionState")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), thread_summaries: generator.generate(vec![path.as_slice(), vec![String::from("threadSummaries")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
