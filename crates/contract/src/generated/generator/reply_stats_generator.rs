use super::super::wirespec::*;
use regex;
use super::super::model::reply_stats::ReplyStats;

pub struct ReplyStatsGenerator;
impl ReplyStatsGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> ReplyStats {
        return ReplyStats { prompt_tokens: generator.generate(vec![path.as_slice(), vec![String::from("promptTokens")].as_slice()].concat(), GeneratorFieldInteger64 { min: None, max: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), completion_tokens: generator.generate(vec![path.as_slice(), vec![String::from("completionTokens")].as_slice()].concat(), GeneratorFieldInteger64 { min: None, max: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), window: generator.generate(vec![path.as_slice(), vec![String::from("window")].as_slice()].concat(), GeneratorFieldInteger64 { min: None, max: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }), tokens_per_second: generator.generate(vec![path.as_slice(), vec![String::from("tokensPerSecond")].as_slice()].concat(), GeneratorFieldNumber64 { min: None, max: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() }) };
    }
}
