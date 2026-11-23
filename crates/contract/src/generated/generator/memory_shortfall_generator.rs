use super::super::wirespec::*;
use regex;
use super::super::model::memory_shortfall::MemoryShortfall;
use super::super::model::instant::Instant;
use super::instant_generator::InstantGenerator;

pub struct MemoryShortfallGenerator;
impl MemoryShortfallGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> MemoryShortfall {
        return MemoryShortfall { model: generator.generate(vec![path.as_slice(), vec![String::from("model")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), model_gb: generator.generate(vec![path.as_slice(), vec![String::from("modelGb")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldNumber64 { min: None, max: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), ceiling_gb: generator.generate(vec![path.as_slice(), vec![String::from("ceilingGb")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldNumber64 { min: None, max: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), fits: generator.generate(vec![path.as_slice(), vec![String::from("fits")].as_slice()].concat(), GeneratorFieldArray { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), size_unknown: generator.generate(vec![path.as_slice(), vec![String::from("sizeUnknown")].as_slice()].concat(), GeneratorFieldArray { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), at: generator.generate(vec![path.as_slice(), vec![String::from("at")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| InstantGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<Instant>() }) };
    }
}
