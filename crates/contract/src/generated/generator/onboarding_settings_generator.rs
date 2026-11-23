use super::super::wirespec::*;
use regex;
use super::super::model::onboarding_settings::OnboardingSettings;

pub struct OnboardingSettingsGenerator;
impl OnboardingSettingsGenerator {
    pub fn generate(generator: &impl Generator, path: Vec<String>) -> OnboardingSettings {
        return OnboardingSettings { user_messages: generator.generate(vec![path.as_slice(), vec![String::from("userMessages")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldInteger64 { min: None, max: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }), minutes: generator.generate(vec![path.as_slice(), vec![String::from("minutes")].as_slice()].concat(), GeneratorFieldNullable { generate: Box::new(|p0| generator.generate(p0, GeneratorFieldInteger64 { min: None, max: None, annotations: Vec::<std::collections::HashMap<String, Box<dyn std::any::Any>>>::new() })) }) };
    }
}
