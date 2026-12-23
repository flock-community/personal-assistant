use super::super::wirespec::*;
use super::super::endpoint::propose_mail_act;
use super::super::model::mail_proposal::MailProposal;
use super::super::model::problem::Problem;

pub struct ProposeMailActClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> propose_mail_act::ProposeMailAct::Call for ProposeMailActClient<'a, S, T> {
    async fn propose_mail_act(&self, id: String) -> Result<propose_mail_act::Response, WirespecError> {
        let request = propose_mail_act::Request::new(id);
        let raw_request = propose_mail_act::ProposeMailAct::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        propose_mail_act::ProposeMailAct::from_raw_response(self.serialization, raw_response)
    }
}
