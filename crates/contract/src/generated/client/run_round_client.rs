use super::super::wirespec::*;
use super::super::endpoint::run_round;
use super::super::model::round_run_result::RoundRunResult;

pub struct RunRoundClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> run_round::RunRound::Call for RunRoundClient<'a, S, T> {
    async fn run_round(&self) -> Result<run_round::Response, WirespecError> {
        let request = run_round::Request::new();
        let raw_request = run_round::RunRound::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        run_round::RunRound::from_raw_response(self.serialization, raw_response)
    }
}
