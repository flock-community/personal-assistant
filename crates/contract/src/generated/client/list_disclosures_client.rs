use super::super::wirespec::*;
use super::super::endpoint::list_disclosures;
use super::super::model::disclosure::Disclosure;

pub struct ListDisclosuresClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> list_disclosures::ListDisclosures::Call for ListDisclosuresClient<'a, S, T> {
    async fn list_disclosures(&self) -> Result<list_disclosures::Response, WirespecError> {
        let request = list_disclosures::Request::new();
        let raw_request = list_disclosures::ListDisclosures::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        list_disclosures::ListDisclosures::from_raw_response(self.serialization, raw_response)
    }
}
