use super::super::wirespec::*;
use regex;
use super::super::model::erasable_fact::ErasableFact;
use super::super::model::provenance::Provenance;
use super::super::model::instant::Instant;
use super::provenance_generator::ProvenanceGenerator;
use super::instant_generator::InstantGenerator;

pub struct ErasableFactGenerator;
impl ErasableFactGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> ErasableFact {
        return ErasableFact { fact_id: generator.generate(vec![path.as_slice(), vec![String::from("factId")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), statement: generator.generate(vec![path.as_slice(), vec![String::from("statement")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), provenance: generator.generate(vec![path.as_slice(), vec![String::from("provenance")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| ProvenanceGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<Provenance>() }), valid_from: generator.generate(vec![path.as_slice(), vec![String::from("validFrom")].as_slice()].concat(), GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p0| InstantGenerator::generate(generator, p0)), r#type: std::any::TypeId::of::<Instant>() }), valid_to: generator.generate(vec![path.as_slice(), vec![String::from("validTo")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldShape { annotations: std::collections::HashMap::<String, Vec<std::collections::HashMap<String, Box<dyn std::any::Any>>>>::new(), generate: Box::new(|p1| InstantGenerator::generate(generator, p1)), r#type: std::any::TypeId::of::<Instant>() })) }) };
    }
}
