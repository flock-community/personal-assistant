use super::super::wirespec::*;
use super::super::endpoint::get_feature;
use super::super::model::feature_view::FeatureView;
use super::super::model::problem::Problem;

pub struct GetFeatureClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> get_feature::GetFeature::Call for GetFeatureClient<'a, S, T> {
    async fn get_feature(&self, id: String) -> Result<get_feature::Response, WirespecError> {
        let request = get_feature::Request::new(id);
        let raw_request = get_feature::GetFeature::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        get_feature::GetFeature::from_raw_response(self.serialization, raw_response)
    }
}
