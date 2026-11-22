use super::super::wirespec::*;
use regex;
use super::super::model::erase_facts_request::EraseFactsRequest;

pub struct EraseFactsRequestGenerator;
impl EraseFactsRequestGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> EraseFactsRequest {
        return EraseFactsRequest { fact_ids: generator.generate(vec![path.as_slice(), vec![String::from("factIds")].as_slice()].concat(), GeneratorFieldArray { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
