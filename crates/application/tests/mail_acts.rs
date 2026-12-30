//! ADR 0066: Archive and Move to inbox in the Mail tab are button acts. The backend decides on every request what it
//! offers: once, always and deny for a checked mail the verdict does not flag, once and deny otherwise. An Always given
//! to the button covers the button only. Nothing is stored while the user decides; a call that is sent writes a
//! Disclosure without a Session first.

use std::sync::Arc;

use chrono::Utc;
use pa_application::port::inbound::{
    AlwaysWithheld, Approvals, MailAct, MailActOutcome, MailActRequest, MailActs,
};
use pa_application::port::outbound::{ApprovalStore, DisclosureStore, MailAssistStore};
use pa_application::service::Services;
use pa_application::settings::Settings;
use pa_application::testing::{Fakes, StubConnector};
use pa_domain::connector::{ApprovalChoice, ApprovalOrigin, ConnectorTool, StandingApproval, ToolKind};
use pa_domain::context::TokenCounter;
use pa_domain::mail::{MailAssistEntry, MailAssistKind, MailAssistOrigin};
use pa_domain::model::ApprovalId;

const ONCE_ALWAYS_DENY: [ApprovalChoice; 3] =
    [ApprovalChoice::Once, ApprovalChoice::Always, ApprovalChoice::Deny];
const ONCE_DENY: [ApprovalChoice; 2] = [ApprovalChoice::Once, ApprovalChoice::Deny];

fn services(fakes: &Fakes) -> Services {
    let tokens: Arc<dyn TokenCounter> = Arc::new(|text: &str| text.len() / 4);
    Services::new(fakes.ports(), Settings::default(), tokens).expect("valid Connectors")
}

/// Stores a verdict on the mail as mail assist writes it, with a sender check that passed.
fn verdict(fakes: &Fakes, mail_id: &str, spam_or_phishing: bool, assistant_instructions: bool) {
    verdict_with_auth(fakes, mail_id, spam_or_phishing, assistant_instructions, "pass");
}

fn verdict_with_auth(
    fakes: &Fakes,
    mail_id: &str,
    spam_or_phishing: bool,
    assistant_instructions: bool,
    auth: &str,
) {
    let body = serde_json::json!({
        "spamOrPhishing": spam_or_phishing,
        "assistantInstructions": assistant_instructions,
        "auth": auth,
        "authDomain": "example.com",
        "reason": "Checked.",
    });
    MailAssistStore::save(
        &*fakes.store,
        &MailAssistEntry {
            mail_id: mail_id.into(),
            thread_id: format!("t-{mail_id}"),
            kind: MailAssistKind::Verdict,
            body: body.to_string(),
            model: None,
            origin: Some(MailAssistOrigin::User),
            created_at: Utc::now(),
            updated_at: Utc::now(),
        },
    )
    .unwrap();
}

fn disclosures(fakes: &Fakes) -> Vec<pa_domain::connector::Disclosure> {
    DisclosureStore::all(&*fakes.store).unwrap()
}

fn grant(fakes: &Fakes, tool: &str, origin: ApprovalOrigin) -> StandingApproval {
    ApprovalStore::grant(
        &*fakes.store,
        &StandingApproval {
            id: ApprovalId::mint(),
            connector: "gmail".into(),
            tool: tool.into(),
            session_id: None,
            origin,
            granted_at: Utc::now(),
        },
    )
    .unwrap()
}

fn request(act: MailAct, offered: &[ApprovalChoice], withheld: Option<AlwaysWithheld>) -> MailActRequest {
    MailActRequest {
        connector: "gmail".into(),
        tool: act.tool().into(),
        arguments: r#"{"message_id":"m1"}"#.into(),
        offered: offered.to_vec(),
        always_withheld: withheld,
    }
}

fn acts_sent(fakes: &Fakes) -> Vec<(String, String)> {
    let gmail = fakes.gmail.as_ref().unwrap();
    gmail
        .calls()
        .into_iter()
        .filter(|(tool, _)| tool.ends_with("archive_message") || tool.ends_with("report_spam"))
        .collect()
}

/// Nothing reached the mailbox, no Disclosure and no Approval was stored.
fn nothing_happened(fakes: &Fakes) {
    assert!(acts_sent(fakes).is_empty());
    assert!(disclosures(fakes).is_empty());
    assert!(fakes.store.approvals().is_empty());
}

const BOTH: [MailAct; 2] = [MailAct::Archive, MailAct::Unarchive];

#[tokio::test]
async fn a_checked_mail_the_verdict_does_not_flag_offers_once_always_and_deny_and_the_first_request_sends_nothing()
 {
    for act in BOTH {
        let fakes = Fakes::new().with_gmail();
        verdict(&fakes, "m1", false, false);
        let services = services(&fakes);

        let outcome = services.mail_acts.act("m1", act, None).await.unwrap();

        assert_eq!(outcome, MailActOutcome::ApprovalNeeded(request(act, &ONCE_ALWAYS_DENY, None)));
        nothing_happened(&fakes);
    }
}

#[tokio::test]
async fn once_sends_the_one_call_with_a_disclosure_without_a_session_and_keeps_no_grant() {
    for act in BOTH {
        let fakes = Fakes::new().with_gmail();
        verdict(&fakes, "m1", false, false);
        let services = services(&fakes);

        let outcome = services.mail_acts.act("m1", act, Some(ApprovalChoice::Once)).await.unwrap();

        assert_eq!(outcome, MailActOutcome::Done(request(act, &ONCE_ALWAYS_DENY, None)));
        assert_eq!(acts_sent(&fakes), [(act.tool().to_string(), r#"{"message_id":"m1"}"#.to_string())]);
        let disclosures = disclosures(&fakes);
        assert_eq!(disclosures.len(), 1);
        let disclosure = &disclosures[0];
        assert_eq!((disclosure.session_id.as_ref(), disclosure.reply_id), (None, None));
        assert_eq!((disclosure.connector.as_str(), disclosure.tool.as_str()), ("gmail", act.tool()));
        assert_eq!(
            (disclosure.arguments.as_str(), disclosure.choice),
            (r#"{"message_id":"m1"}"#, ApprovalChoice::Once)
        );
        assert!(services.approvals.standing_always().await.unwrap().is_empty());
        assert!(fakes.store.approvals().is_empty(), "no pending Approval row for a button act");
    }
}

#[tokio::test]
async fn always_keeps_a_button_grant_for_that_tool_and_the_next_first_request_is_done_without_asking() {
    let fakes = Fakes::new().with_gmail();
    verdict(&fakes, "m1", false, false);
    let services = services(&fakes);

    services.mail_acts.act("m1", MailAct::Archive, Some(ApprovalChoice::Always)).await.unwrap();
    let again = services.mail_acts.act("m1", MailAct::Archive, None).await.unwrap();

    assert_eq!(again, MailActOutcome::Done(request(MailAct::Archive, &ONCE_ALWAYS_DENY, None)));
    let standing = services.approvals.standing_always().await.unwrap();
    assert_eq!(standing.len(), 1);
    assert_eq!(
        (standing[0].connector.as_str(), standing[0].tool.as_str(), standing[0].origin),
        ("gmail", "archive_message", ApprovalOrigin::Button)
    );
    assert_eq!(acts_sent(&fakes).len(), 2);
    let newest = disclosures(&fakes).remove(0);
    assert_eq!((newest.approval_id, newest.choice), (standing[0].id, ApprovalChoice::Always));
    // Archive and its undo are two tools: the grant for one does not cover the other.
    let undo = services.mail_acts.act("m1", MailAct::Unarchive, None).await.unwrap();
    assert_eq!(undo, MailActOutcome::ApprovalNeeded(request(MailAct::Unarchive, &ONCE_ALWAYS_DENY, None)));
}

#[tokio::test]
async fn deny_sends_nothing_and_stores_nothing() {
    let fakes = Fakes::new().with_gmail();
    verdict(&fakes, "m1", false, false);
    let services = services(&fakes);

    let outcome = services.mail_acts.act("m1", MailAct::Archive, Some(ApprovalChoice::Deny)).await.unwrap();

    assert_eq!(outcome, MailActOutcome::Denied(request(MailAct::Archive, &ONCE_ALWAYS_DENY, None)));
    nothing_happened(&fakes);
    assert!(services.approvals.standing_always().await.unwrap().is_empty());
}

/// For a flagged mail, a mail whose sender check failed (decision #32) and a mail with no verdict: once and deny only,
/// "always" sent anyway is refused, and an Always the button holds does not cover the mail.
#[tokio::test]
async fn a_flagged_mail_and_a_mail_without_a_verdict_offer_once_and_deny_only_and_no_always_covers_them() {
    let conditions = [
        ("phishing", Some((true, false, "pass")), AlwaysWithheld::Flagged),
        ("instructions", Some((false, true, "pass")), AlwaysWithheld::Flagged),
        ("sender check failed", Some((false, false, "fail")), AlwaysWithheld::Flagged),
        ("unchecked", None, AlwaysWithheld::Unchecked),
    ];
    for act in BOTH {
        for (name, flags, withheld) in conditions {
            let fakes = Fakes::new().with_gmail();
            if let Some((spam, instructions, auth)) = flags {
                verdict_with_auth(&fakes, "m1", spam, instructions, auth);
            }
            let services = services(&fakes);
            let asked = MailActOutcome::ApprovalNeeded(request(act, &ONCE_DENY, Some(withheld)));

            assert_eq!(services.mail_acts.act("m1", act, None).await.unwrap(), asked, "{name}");
            assert_eq!(
                services.mail_acts.act("m1", act, Some(ApprovalChoice::Always)).await.unwrap(),
                MailActOutcome::NotOffered,
                "{name}"
            );
            assert_eq!(
                services.mail_acts.act("m1", act, Some(ApprovalChoice::Session)).await.unwrap(),
                MailActOutcome::NotOffered,
                "{name}"
            );
            nothing_happened(&fakes);
            assert!(services.approvals.standing_always().await.unwrap().is_empty(), "{name}");

            grant(&fakes, act.tool(), ApprovalOrigin::Button);
            assert_eq!(services.mail_acts.act("m1", act, None).await.unwrap(), asked, "{name}");
            nothing_happened(&fakes);

            let once = services.mail_acts.act("m1", act, Some(ApprovalChoice::Once)).await.unwrap();
            assert_eq!(once, MailActOutcome::Done(request(act, &ONCE_DENY, Some(withheld))), "{name}");
            assert_eq!(acts_sent(&fakes).len(), 1, "{name}");
        }
    }
}

/// The Always grant is stored only once the act was sent: a send the port refuses leaves no grant, and a call that
/// failed after its Disclosure keeps it, under the id the Disclosure names.
#[tokio::test]
async fn an_always_is_kept_only_after_the_act_was_sent() {
    let fakes = Fakes::new().with_gmail();
    verdict(&fakes, "m1", false, false);
    let gmail = fakes.gmail.clone().unwrap();
    gmail.switch_off();
    let services = services(&fakes);

    let refused = services.mail_acts.act("m1", MailAct::Archive, Some(ApprovalChoice::Always)).await.unwrap();

    assert_eq!(refused, MailActOutcome::Unavailable);
    nothing_happened(&fakes);
    assert!(services.approvals.standing_always().await.unwrap().is_empty());

    gmail.switch_on();
    gmail.fail("archive_message");
    let failed = services.mail_acts.act("m1", MailAct::Archive, Some(ApprovalChoice::Always)).await.unwrap();

    assert_eq!(failed, MailActOutcome::Failed);
    let standing = services.approvals.standing_always().await.unwrap();
    assert_eq!(standing.len(), 1);
    assert_eq!(disclosures(&fakes)[0].approval_id, standing[0].id);
}

#[tokio::test]
async fn an_always_given_to_the_model_does_not_cover_the_button() {
    let fakes = Fakes::new().with_gmail();
    verdict(&fakes, "m1", false, false);
    grant(&fakes, "archive_message", ApprovalOrigin::Model);
    let services = services(&fakes);

    let outcome = services.mail_acts.act("m1", MailAct::Archive, None).await.unwrap();

    assert_eq!(outcome, MailActOutcome::ApprovalNeeded(request(MailAct::Archive, &ONCE_ALWAYS_DENY, None)));
    nothing_happened(&fakes);
}

#[tokio::test]
async fn the_disclosure_is_saved_before_the_call_and_stays_when_the_call_fails() {
    let fakes = Fakes::new().with_gmail();
    verdict(&fakes, "m1", false, false);
    let gmail = fakes.gmail.clone().unwrap();
    gmail.fail("archive_message");
    let services = services(&fakes);

    let outcome = services.mail_acts.act("m1", MailAct::Archive, Some(ApprovalChoice::Once)).await.unwrap();

    assert_eq!(outcome, MailActOutcome::Failed);
    assert_eq!(gmail.disclosures_at_call(), [1]);
    let kept = disclosures(&fakes);
    assert_eq!(kept.len(), 1);
    assert_eq!((kept[0].tool.as_str(), kept[0].session_id.as_ref()), ("archive_message", None));
}

/// A call the Connector refused, such as Move to inbox of a mail in Trash: nothing was changed. The Disclosure stays,
/// as the read of the labels did leave the machine, and a new Always is not kept.
#[tokio::test]
async fn a_refused_call_says_nothing_was_changed_keeps_its_disclosure_and_no_always() {
    let fakes = Fakes::new().with_gmail();
    verdict(&fakes, "m1", false, false);
    let gmail = fakes.gmail.clone().unwrap();
    gmail.refuse("unarchive_message");
    let services = services(&fakes);

    let outcome =
        services.mail_acts.act("m1", MailAct::Unarchive, Some(ApprovalChoice::Always)).await.unwrap();

    assert_eq!(outcome, MailActOutcome::Refused);
    assert_eq!(disclosures(&fakes).len(), 1);
    assert!(services.approvals.standing_always().await.unwrap().is_empty());
}

#[tokio::test]
async fn without_gmail_or_with_an_id_that_is_not_a_mail_id_nothing_is_sent_or_stored() {
    let off = Fakes::new();
    assert_eq!(
        services(&off).mail_acts.act("m1", MailAct::Archive, Some(ApprovalChoice::Once)).await.unwrap(),
        MailActOutcome::Unavailable
    );
    assert!(disclosures(&off).is_empty());

    let fakes = Fakes::new().with_gmail();
    verdict(&fakes, "m1", false, false);
    let services = services(&fakes);
    for id in ["../../settings", "m1/send", "", "m 1"] {
        let outcome = services.mail_acts.act(id, MailAct::Archive, Some(ApprovalChoice::Once)).await.unwrap();
        assert_eq!(outcome, MailActOutcome::Unavailable, "{id}");
    }
    nothing_happened(&fakes);
}

const SPAM_ACTS: [MailAct; 2] = [MailAct::ReportSpam, MailAct::UnreportSpam];

/// ADR 0078: Report spam and its undo offer once and deny for every mail, whatever the verdict says, and say why.
#[tokio::test]
async fn report_spam_and_its_undo_offer_once_and_deny_only_for_a_flagged_an_unflagged_and_an_unchecked_mail()
{
    let conditions =
        [("flagged", Some((true, false, "pass"))), ("clean", Some((false, false, "pass"))), ("none", None)];
    for act in SPAM_ACTS {
        for (name, flags) in conditions {
            let fakes = Fakes::new().with_gmail();
            fakes.gmail.as_ref().unwrap().put_in_spam("m1");
            if let Some((spam, instructions, auth)) = flags {
                verdict_with_auth(&fakes, "m1", spam, instructions, auth);
            }
            let services = services(&fakes);

            let outcome = services.mail_acts.act("m1", act, None).await.unwrap();

            assert_eq!(
                outcome,
                MailActOutcome::ApprovalNeeded(request(act, &ONCE_DENY, Some(AlwaysWithheld::Never))),
                "{name}"
            );
            nothing_happened(&fakes);
        }
    }
}

/// Always is answered NotOffered and stores no grant, and a standing button grant, for the same tool or for archive,
/// does not make the first request send.
#[tokio::test]
async fn always_is_not_offered_for_report_spam_and_no_standing_grant_covers_it() {
    for act in SPAM_ACTS {
        let fakes = Fakes::new().with_gmail();
        fakes.gmail.as_ref().unwrap().put_in_spam("m1");
        verdict(&fakes, "m1", false, false);
        let services = services(&fakes);

        let always = services.mail_acts.act("m1", act, Some(ApprovalChoice::Always)).await.unwrap();

        assert_eq!(always, MailActOutcome::NotOffered);
        nothing_happened(&fakes);
        assert!(services.approvals.standing_always().await.unwrap().is_empty());
        grant(&fakes, "archive_message", ApprovalOrigin::Button);
        grant(&fakes, act.tool(), ApprovalOrigin::Button);
        let again = services.mail_acts.act("m1", act, None).await.unwrap();
        assert_eq!(
            again,
            MailActOutcome::ApprovalNeeded(request(act, &ONCE_DENY, Some(AlwaysWithheld::Never)))
        );
        nothing_happened(&fakes);
    }
}

#[tokio::test]
async fn not_spam_for_a_mail_that_is_not_in_spam_asks_nothing_and_writes_no_disclosure() {
    let fakes = Fakes::new().with_gmail();
    verdict(&fakes, "m1", false, false);
    let services = services(&fakes);

    for choice in [None, Some(ApprovalChoice::Once), Some(ApprovalChoice::Deny)] {
        let outcome = services.mail_acts.act("m1", MailAct::UnreportSpam, choice).await.unwrap();
        assert_eq!(outcome, MailActOutcome::NotInSpam, "{choice:?}");
    }

    nothing_happened(&fakes);
}

#[tokio::test]
async fn deny_sends_nothing_for_report_spam_and_once_writes_the_disclosure_before_the_call() {
    let fakes = Fakes::new().with_gmail();
    verdict(&fakes, "m1", true, false);
    let gmail = fakes.gmail.clone().unwrap();
    gmail.watch(fakes.store.clone());
    let services = services(&fakes);

    let denied = services.mail_acts.act("m1", MailAct::ReportSpam, Some(ApprovalChoice::Deny)).await.unwrap();

    assert_eq!(
        denied,
        MailActOutcome::Denied(request(MailAct::ReportSpam, &ONCE_DENY, Some(AlwaysWithheld::Never)))
    );
    nothing_happened(&fakes);
    let once = services.mail_acts.act("m1", MailAct::ReportSpam, Some(ApprovalChoice::Once)).await.unwrap();

    assert_eq!(
        once,
        MailActOutcome::Done(request(MailAct::ReportSpam, &ONCE_DENY, Some(AlwaysWithheld::Never)))
    );
    assert_eq!(acts_sent(&fakes), [("report_spam".to_string(), r#"{"message_id":"m1"}"#.to_string())]);
    assert_eq!(gmail.disclosures_at_call(), [1]);
    assert_eq!(disclosures(&fakes).len(), 1);
    assert!(services.approvals.standing_always().await.unwrap().is_empty());
}

/// The account takes no act yet: nothing is asked, and the act does not go to Gmail.
#[tokio::test]
async fn an_act_on_a_mail_of_another_account_never_goes_to_gmail() {
    let mut fakes = Fakes::new().with_gmail();
    let work = Arc::new(StubConnector::with_tools("mail-work", Vec::new()));
    fakes.connectors.push(work.clone());
    verdict(&fakes, "mail-work_1-a", false, false);
    let services = services(&fakes);

    for mail in ["mail-work_1-a", "mail-home_1-a"] {
        for choice in [None, Some(ApprovalChoice::Once), Some(ApprovalChoice::Always)] {
            for act in [MailAct::Archive, MailAct::Unarchive, MailAct::ReportSpam] {
                let outcome = services.mail_acts.act(mail, act, choice).await.unwrap();
                assert_eq!(outcome, MailActOutcome::Unavailable);
            }
        }
    }
    assert!(fakes.gmail.as_ref().unwrap().calls().is_empty() && work.calls().is_empty());
    assert!(DisclosureStore::all(&*fakes.store).unwrap().is_empty());
}

const WORK_MAIL: &str = "mail-work_1-a";
const ALL_ACTS: [MailAct; 4] =
    [MailAct::Archive, MailAct::Unarchive, MailAct::ReportSpam, MailAct::UnreportSpam];

/// The mail account `mail-work` with these acts.
fn work(acts: &[MailAct]) -> StubConnector {
    let tools = acts.iter().map(|act| ConnectorTool {
        name: act.tool().into(),
        description: String::new(),
        parameters_schema: "{}".into(),
        kind: ToolKind::OutwardAct,
        choices: vec![ApprovalChoice::Once, ApprovalChoice::Session],
        editable: false,
    });
    let work = StubConnector::with_tools("mail-work", tools.collect());
    *work.result.lock().unwrap() = Some(r#"{"id":"mail-work_1-a","in_spam":true}"#.into());
    work
}

/// `test.always-per-account`: an Always is for one act of one account.
#[tokio::test]
async fn an_always_of_one_account_does_not_cover_another_and_the_disclosure_names_the_account() {
    let fakes = Fakes::new().with_gmail().with_connector(work(&ALL_ACTS));
    for id in ["m1", WORK_MAIL] {
        verdict(&fakes, id, false, false);
    }
    grant(&fakes, "archive_message", ApprovalOrigin::Button);
    let (services, work) = (services(&fakes), fakes.connectors[0].clone());
    let request = MailActRequest {
        connector: "mail-work".into(),
        arguments: format!(r#"{{"message_id":"{WORK_MAIL}"}}"#),
        ..request(MailAct::Archive, &ONCE_ALWAYS_DENY, None)
    };

    let act = |id: &'static str, choice| services.mail_acts.act(id, MailAct::Archive, choice);
    assert_eq!(act(WORK_MAIL, None).await.unwrap(), MailActOutcome::ApprovalNeeded(request.clone()));
    assert!(work.calls().is_empty());
    let always = act(WORK_MAIL, Some(ApprovalChoice::Always)).await.unwrap();
    assert_eq!(always, MailActOutcome::Done(request.clone()));
    assert_eq!(act(WORK_MAIL, None).await.unwrap(), MailActOutcome::Done(request));

    assert_eq!(work.calls().len(), 2);
    assert!(fakes.gmail.as_ref().unwrap().calls().is_empty(), "nothing goes to Gmail");
    assert!(disclosures(&fakes).iter().all(|sent| sent.connector == "mail-work"));
    let mut held: Vec<String> = services
        .approvals
        .standing_always()
        .await
        .unwrap()
        .into_iter()
        .map(|always| always.connector)
        .collect();
    held.sort();
    assert_eq!(held, ["gmail", "mail-work"]);
}

/// The rule of ADR 0066 holds as it is. A mail of such an account has no sender check, which is not a failed one.
#[tokio::test]
async fn a_mail_of_another_account_offers_always_only_with_a_verdict_that_does_not_flag_it() {
    let conditions = [
        (None, Some(AlwaysWithheld::Unchecked)),
        (Some(true), Some(AlwaysWithheld::Flagged)),
        (Some(false), None),
    ];
    for (flagged, withheld) in conditions {
        let fakes = Fakes::new().with_connector(work(&ALL_ACTS));
        if let Some(flagged) = flagged {
            verdict_with_auth(&fakes, WORK_MAIL, flagged, false, "missing");
        }
        let asked = services(&fakes).mail_acts.act(WORK_MAIL, MailAct::Archive, None).await.unwrap();
        let MailActOutcome::ApprovalNeeded(request) = asked else { panic!("{asked:?}") };
        assert_eq!(request.always_withheld, withheld);
        assert_eq!(request.offered.contains(&ApprovalChoice::Always), withheld.is_none());
    }
}

#[tokio::test]
async fn without_gmail_every_act_of_another_account_works_and_one_it_does_not_have_is_unavailable() {
    let fakes = Fakes::new().with_connector(work(&ALL_ACTS));
    let every = services(&fakes);
    for act in ALL_ACTS {
        let sent = every.mail_acts.act(WORK_MAIL, act, Some(ApprovalChoice::Once)).await.unwrap();
        assert!(matches!(sent, MailActOutcome::Done(_)), "{sent:?}");
    }
    assert_eq!(disclosures(&fakes).len(), 4);
    assert_eq!(every.mail_acts.act("m1", MailAct::Archive, None).await.unwrap(), MailActOutcome::Unavailable);

    let fakes = Fakes::new().with_gmail().with_connector(work(&[MailAct::ReportSpam, MailAct::UnreportSpam]));
    let some = services(&fakes);
    for (id, act) in [
        (WORK_MAIL, MailAct::Archive),
        (WORK_MAIL, MailAct::Unarchive),
        ("mail-home_1-a", MailAct::Archive),
        ("mail-home_1-a", MailAct::ReportSpam),
    ] {
        assert_eq!(some.mail_acts.act(id, act, None).await.unwrap(), MailActOutcome::Unavailable, "{id}");
    }
    nothing_happened(&fakes);
}

/// Its Approvals were taken back with the account, so the act that ended with it does not leave a new one.
#[tokio::test]
async fn an_always_is_not_kept_for_an_account_that_is_removed_during_the_act() {
    let fakes = Fakes::new().with_connector(work(&ALL_ACTS));
    verdict(&fakes, WORK_MAIL, false, false);
    let (services, work) = (services(&fakes), fakes.connectors[0].clone());
    work.fail("archive_message");
    *work.off_after.lock().unwrap() = Some("archive_message".into());

    let ended =
        services.mail_acts.act(WORK_MAIL, MailAct::Archive, Some(ApprovalChoice::Always)).await.unwrap();

    assert_eq!(ended, MailActOutcome::Failed);
    assert!(services.approvals.standing_always().await.unwrap().is_empty());
}
