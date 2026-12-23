use super::super::wirespec::*;
use super::super::endpoint::run_feature_action;
use super::super::model::feature_action_request::FeatureActionRequest;
use super::super::model::feature_view::FeatureView;
use super::super::model::problem::Problem;
use super::super::model::feature_problem::FeatureProblem;

pub struct RunFeatureActionClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> run_feature_action::RunFeatureAction::Call for RunFeatureActionClient<'a, S, T> {
    async fn run_feature_action(&self, id: String, action: String, body: FeatureActionRequest) -> Result<run_feature_action::Response, WirespecError> {
        let request = run_feature_action::Request::new(id, action, body);
        let raw_request = run_feature_action::RunFeatureAction::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        run_feature_action::RunFeatureAction::from_raw_response(self.serialization, raw_response)
    }
}
