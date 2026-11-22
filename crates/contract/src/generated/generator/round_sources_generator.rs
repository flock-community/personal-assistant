use super::super::wirespec::*;
use regex;
use super::super::model::round_sources::RoundSources;

pub struct RoundSourcesGenerator;
impl RoundSourcesGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> RoundSources {
        return RoundSources { vault: generator.generate(vec![path.as_slice(), vec![String::from("vault")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), note_tasks: generator.generate(vec![path.as_slice(), vec![String::from("noteTasks")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), calendar: generator.generate(vec![path.as_slice(), vec![String::from("calendar")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), mail: generator.generate(vec![path.as_slice(), vec![String::from("mail")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldBoolean { annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
