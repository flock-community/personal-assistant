use super::super::wirespec::*;
use super::super::endpoint::get_features;
use super::super::model::feature_view::FeatureView;

pub struct GetFeaturesClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> get_features::GetFeatures::Call for GetFeaturesClient<'a, S, T> {
    async fn get_features(&self) -> Result<get_features::Response, WirespecError> {
        let request = get_features::Request::new();
        let raw_request = get_features::GetFeatures::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        get_features::GetFeatures::from_raw_response(self.serialization, raw_response)
    }
}
