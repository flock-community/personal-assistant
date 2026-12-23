use super::super::wirespec::*;
use super::super::endpoint::save_feature_settings;
use super::super::model::feature_settings::FeatureSettings;
use super::super::model::feature_view::FeatureView;
use super::super::model::problem::Problem;
use super::super::model::feature_problem::FeatureProblem;

pub struct SaveFeatureSettingsClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> save_feature_settings::SaveFeatureSettings::Call for SaveFeatureSettingsClient<'a, S, T> {
    async fn save_feature_settings(&self, id: String, body: FeatureSettings) -> Result<save_feature_settings::Response, WirespecError> {
        let request = save_feature_settings::Request::new(id, body);
        let raw_request = save_feature_settings::SaveFeatureSettings::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        save_feature_settings::SaveFeatureSettings::from_raw_response(self.serialization, raw_response)
    }
}
