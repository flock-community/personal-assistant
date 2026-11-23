use super::super::wirespec::*;
use regex;
use super::super::model::model_health::ModelHealth;
use super::super::model::memory_shortfall::MemoryShortfall;
use super::memory_shortfall_generator::MemoryShortfallGenerator;

pub struct ModelHealthGenerator;
impl ModelHealthGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> ModelHealth {
        return ModelHealth { shortfall: generator.generate(vec![path.as_slice(), vec![String::from("shortfall")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::from([(String::from("model"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("modelGb"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("ceilingGb"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("fits"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("sizeUnknown"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new()), (String::from("at"), Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new())]), generate: Box::new(|p1| MemoryShortfallGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<MemoryShortfall>() })) }), waiting: generator.generate(vec![path.as_slice(), vec![String::from("waiting")].as_slice()].concat(), GeneratorFieldInteger64 { min: None, max: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
