use super::super::wirespec::*;
use regex;
use super::super::model::speech_install::SpeechInstall;

pub struct SpeechInstallGenerator;
impl SpeechInstallGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> SpeechInstall {
        return SpeechInstall { state: generator.generate(vec![path.as_slice(), vec![String::from("state")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), model: generator.generate(vec![path.as_slice(), vec![String::from("model")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), done_bytes: generator.generate(vec![path.as_slice(), vec![String::from("doneBytes")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldInteger64 { min: None, max: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), total_bytes: generator.generate(vec![path.as_slice(), vec![String::from("totalBytes")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldInteger64 { min: None, max: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), problem: generator.generate(vec![path.as_slice(), vec![String::from("problem")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
