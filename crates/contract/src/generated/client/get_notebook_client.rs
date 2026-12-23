use super::super::wirespec::*;
use super::super::endpoint::get_notebook;
use super::super::model::notebook::Notebook;

pub struct GetNotebookClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> get_notebook::GetNotebook::Call for GetNotebookClient<'a, S, T> {
    async fn get_notebook(&self) -> Result<get_notebook::Response, WirespecError> {
        let request = get_notebook::Request::new();
        let raw_request = get_notebook::GetNotebook::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        get_notebook::GetNotebook::from_raw_response(self.serialization, raw_response)
    }
}
