//! The Features the backend ships (ADR 0062). `registry` is the one place that lists them, in the order the Features
//! page shows them within a group. Every Feature ends up in a crate of its own; the built-in ones in `features/` still
//! live here and move one at a time, and `NOT_YET_IN_A_CRATE` names them so the debt stays visible.

mod voice_notes;

use std::sync::Arc;

use pa_application::feature::{Feature, FeatureRegistry, TaskSyncFeature};
use pa_application::service::Services;

use crate::config::Config;
use crate::extensions;

/// The built-in Features whose code is still in the composition root. The test below keeps it true.
#[cfg(test)]
const NOT_YET_IN_A_CRATE: [&str; 1] = [voice_notes::ID];

/// Every Feature of the build: the built-in ones over the services, and one for each shipped task Extension.
pub fn registry(config: &Config, services: &Services) -> FeatureRegistry {
    let mut features: Vec<Arc<dyn Feature>> = vec![Arc::new(voice_notes::VoiceNotesFeature::new(
        services.transcription.clone(),
        services.harness.clone(),
    ))];
    for shipped in extensions::shipped(config) {
        features.push(Arc::new(TaskSyncFeature::new(
            services.sync.clone(),
            &shipped.description,
            shipped.icon,
            Vec::new(),
        )));
    }
    FeatureRegistry::new(features)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_module_in_features_is_named_as_not_yet_in_a_crate() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/features");
        let mut modules: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|entry| {
                let name = entry.unwrap().file_name().to_string_lossy().to_string();
                name.strip_suffix(".rs").map(|stem| stem.replace('_', "-"))
            })
            .collect();
        modules.sort();
        let mut named: Vec<String> = NOT_YET_IN_A_CRATE.iter().map(ToString::to_string).collect();
        named.sort();
        assert_eq!(modules, named, "a built-in Feature moved to a crate, or a new one was added here");
    }
}
