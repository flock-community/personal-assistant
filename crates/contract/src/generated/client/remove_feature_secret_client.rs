use super::super::wirespec::*;
use super::super::endpoint::remove_feature_secret;
use super::super::model::feature_view::FeatureView;
use super::super::model::problem::Problem;
use super::super::model::feature_problem::FeatureProblem;

pub struct RemoveFeatureSecretClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> remove_feature_secret::RemoveFeatureSecret::Call for RemoveFeatureSecretClient<'a, S, T> {
    async fn remove_feature_secret(&self, id: String, key: String) -> Result<remove_feature_secret::Response, WirespecError> {
        let request = remove_feature_secret::Request::new(id, key);
        let raw_request = remove_feature_secret::RemoveFeatureSecret::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        remove_feature_secret::RemoveFeatureSecret::from_raw_response(self.serialization, raw_response)
    }
}
