use super::super::wirespec::*;
use super::super::endpoint::discuss_mail;
use super::super::model::session::Session;
use super::super::model::problem::Problem;

pub struct DiscussMailClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> discuss_mail::DiscussMail::Call for DiscussMailClient<'a, S, T> {
    async fn discuss_mail(&self, id: String) -> Result<discuss_mail::Response, WirespecError> {
        let request = discuss_mail::Request::new(id);
        let raw_request = discuss_mail::DiscussMail::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        discuss_mail::DiscussMail::from_raw_response(self.serialization, raw_response)
    }
}
