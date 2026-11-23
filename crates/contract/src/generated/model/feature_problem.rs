use super::super::wirespec::*;
use regex;
use super::feature_question::FeatureQuestion;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct FeatureProblem {
    #[serde(rename = "code")]
    pub code: String,
    #[serde(rename = "description")]
    pub description: Option<String>,
    #[serde(rename = "question")]
    pub question: Option<FeatureQuestion>,
}
impl FeatureProblem {
    pub fn validate(&self) -> Vec<String> {
        return self.question.as_ref().map(|it| it.validate().iter().map(|e| format!("question.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new());
    }
}
