use super::super::wirespec::*;
use super::super::endpoint::get_feature_media;
use super::super::model::problem::Problem;

pub struct GetFeatureMediaClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> get_feature_media::GetFeatureMedia::Call for GetFeatureMediaClient<'a, S, T> {
    async fn get_feature_media(&self, id: String, name: String) -> Result<get_feature_media::Response, WirespecError> {
        let request = get_feature_media::Request::new(id, name);
        let raw_request = get_feature_media::GetFeatureMedia::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        get_feature_media::GetFeatureMedia::from_raw_response(self.serialization, raw_response)
    }
}
