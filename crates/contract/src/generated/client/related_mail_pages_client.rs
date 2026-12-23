use super::super::wirespec::*;
use super::super::endpoint::related_mail_pages;
use super::super::model::related_pages::RelatedPages;
use super::super::model::problem::Problem;

pub struct RelatedMailPagesClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> related_mail_pages::RelatedMailPages::Call for RelatedMailPagesClient<'a, S, T> {
    async fn related_mail_pages(&self, id: String) -> Result<related_mail_pages::Response, WirespecError> {
        let request = related_mail_pages::Request::new(id);
        let raw_request = related_mail_pages::RelatedMailPages::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        related_mail_pages::RelatedMailPages::from_raw_response(self.serialization, raw_response)
    }
}
