use super::super::wirespec::*;
use regex;
use super::super::model::find_facts_request::FindFactsRequest;

pub struct FindFactsRequestGenerator;
impl FindFactsRequestGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> FindFactsRequest {
        return FindFactsRequest { request: generator.generate(vec![path.as_slice(), vec![String::from("request")].as_slice()].concat(), GeneratorFieldString { regex: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
