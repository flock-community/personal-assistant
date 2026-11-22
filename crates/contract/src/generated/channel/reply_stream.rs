use super::super::wirespec::*;
use regex;
use super::super::model::reply_event::ReplyEvent;

pub mod ReplyStream {
    use super::*;
    pub trait Sender {
        fn reply_stream(&self, message: ReplyEvent);
    }
    pub trait Listener {
        fn reply_stream(&self, handler: Box<dyn Fn(ReplyEvent) -> ()>);
    }
}
