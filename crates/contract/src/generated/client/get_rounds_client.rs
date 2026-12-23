use super::super::wirespec::*;
use super::super::endpoint::get_rounds;
use super::super::model::round_status::RoundStatus;

pub struct GetRoundsClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> get_rounds::GetRounds::Call for GetRoundsClient<'a, S, T> {
    async fn get_rounds(&self) -> Result<get_rounds::Response, WirespecError> {
        let request = get_rounds::Request::new();
        let raw_request = get_rounds::GetRounds::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        get_rounds::GetRounds::from_raw_response(self.serialization, raw_response)
    }
}
