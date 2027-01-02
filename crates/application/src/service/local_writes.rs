//! The Approval of a change the model makes on this machine, to a Task or a Local Event, in a turn that holds Connector
//! content (ADR 0065, ADR 0070, ADR 0077).

use chrono::{DateTime, Utc};
use pa_domain::connector::{
    ApprovalChoice, ApprovalStatus, PendingApproval, ToolCall, ToolExchange, ToolKind,
};
use pa_domain::model::ApprovalId;

use super::outbound::{NOT_ON_OFFER, TurnInProgress, canonical_json, hash};

/// The request for `call`: the write may come from the Connector content rather than the user. `connector` is the name
/// it carries in the place of a Connector's, `described` says what the write does, and `group` is the first request the
/// turn holds already, which this one waits with. Err tells the model that the arguments are not a JSON object.
pub(super) fn request(
    turn: &TurnInProgress<'_>,
    call: &ToolCall,
    group: Option<ApprovalId>,
    connector: &str,
    described: fn(&ToolCall) -> String,
    requested_at: DateTime<Utc>,
) -> Result<Box<PendingApproval>, Box<ToolExchange>> {
    let Some(arguments) = canonical_json(&call.arguments) else {
        return Err(Box::new(ToolExchange::told(call.clone(), NOT_ON_OFFER)));
    };
    let call = ToolCall { arguments, ..call.clone() };
    let id = ApprovalId::mint();
    Ok(Box::new(PendingApproval {
        id,
        group: group.unwrap_or(id),
        session_id: turn.session_id.clone(),
        connector: connector.into(),
        tool: call.name.clone(),
        kind: ToolKind::OutwardAct,
        offered: vec![ApprovalChoice::Once, ApprovalChoice::Deny],
        arguments_hash: hash(&call.arguments),
        diff: Some(described(&call)),
        editable: false,
        edited: false,
        answers: turn.answers.to_vec(),
        reply_id: turn.reply_id,
        exchanges: turn.exchanges.to_vec(),
        requested_at,
        status: ApprovalStatus::Pending,
        choice: None,
        reason: None,
        result: None,
        resumed: false,
        progress: None,
        call,
    }))
}

/// What the model is told about an answered request whose write must not run: the user refused it, it ran before a
/// restart, or its arguments changed. None when the write is to be made now.
pub(super) fn settled(pending: &PendingApproval) -> Option<ToolExchange> {
    let call = || pending.call.clone();
    if pending.status == ApprovalStatus::Denied {
        let reason = pending.reason.as_ref().map(|r| format!(" Their reason: {r}")).unwrap_or_default();
        return Some(ToolExchange::told(
            call(),
            format!("The user declined this change, so nothing was changed.{reason}"),
        ));
    }
    if let Some(result) = &pending.result {
        // shortcut: a write resumed from its stored result has no links; store them with the result if they are missed.
        return Some(ToolExchange {
            call: call(),
            result: result.clone(),
            connector_content: true,
            links: Vec::new(),
        });
    }
    (hash(&pending.call.arguments) != pending.arguments_hash).then(|| {
        ToolExchange::told(call(), "The request changed after the user approved it, so nothing was changed.")
    })
}
