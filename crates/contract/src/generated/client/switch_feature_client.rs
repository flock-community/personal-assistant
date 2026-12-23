use super::super::wirespec::*;
use super::super::endpoint::switch_feature;
use super::super::model::feature_switch::FeatureSwitch;
use super::super::model::feature_view::FeatureView;
use super::super::model::problem::Problem;
use super::super::model::feature_problem::FeatureProblem;

pub struct SwitchFeatureClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> switch_feature::SwitchFeature::Call for SwitchFeatureClient<'a, S, T> {
    async fn switch_feature(&self, id: String, body: FeatureSwitch) -> Result<switch_feature::Response, WirespecError> {
        let request = switch_feature::Request::new(id, body);
        let raw_request = switch_feature::SwitchFeature::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        switch_feature::SwitchFeature::from_raw_response(self.serialization, raw_response)
    }
}
