use super::super::wirespec::*;
use super::super::endpoint::answer_approval;
use super::super::model::approval_id::ApprovalId;
use super::super::model::approval_answer::ApprovalAnswer;
use super::super::model::approval_decision::ApprovalDecision;
use super::super::model::problem::Problem;

pub struct AnswerApprovalClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> answer_approval::AnswerApproval::Call for AnswerApprovalClient<'a, S, T> {
    async fn answer_approval(&self, id: ApprovalId, body: ApprovalAnswer) -> Result<answer_approval::Response, WirespecError> {
        let request = answer_approval::Request::new(id, body);
        let raw_request = answer_approval::AnswerApproval::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        answer_approval::AnswerApproval::from_raw_response(self.serialization, raw_response)
    }
}
