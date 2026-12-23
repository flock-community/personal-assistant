use super::super::wirespec::*;
use super::super::endpoint::set_feature_secret;
use super::super::model::feature_secret::FeatureSecret;
use super::super::model::feature_view::FeatureView;
use super::super::model::problem::Problem;
use super::super::model::feature_problem::FeatureProblem;

pub struct SetFeatureSecretClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> set_feature_secret::SetFeatureSecret::Call for SetFeatureSecretClient<'a, S, T> {
    async fn set_feature_secret(&self, id: String, key: String, body: FeatureSecret) -> Result<set_feature_secret::Response, WirespecError> {
        let request = set_feature_secret::Request::new(id, key, body);
        let raw_request = set_feature_secret::SetFeatureSecret::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        set_feature_secret::SetFeatureSecret::from_raw_response(self.serialization, raw_response)
    }
}
