//! The Chore's rules (ADR 0100): what comes next from the saved steps, which passages and points are kept, and what
//! the answer says.

use chrono::NaiveDate;
use pa_domain::chore::{
    Chore, ChoreState, ChoreStep, HITS, MAX_WORK_MS, Next, Outcome, Point, Room, Source, StepAction,
    StepState, answer, checked_points, erase_call, next, points_prompt, read_prompt, search_steps, verified,
};
use pa_domain::model::{ApprovalId, ChoreId, MessageId, SessionId};

fn chore() -> Chore {
    Chore {
        id: ChoreId::mint(),
        session_id: SessionId("s".into()),
        reply_id: MessageId::mint(),
        approval_id: ApprovalId::mint(),
        question: "What did we agree about the kitchen?".into(),
        notes: true,
        accounts: vec!["gmail".into()],
        state: ChoreState::Working,
        worked_ms: 0,
        created_at: "2026-12-01T09:00:00Z".parse().unwrap(),
        ended_at: None,
    }
}

fn mail(id: usize) -> Source {
    Source {
        place: "gmail".into(),
        id: format!("m{id}"),
        title: format!("Kitchen {id}"),
        from: "Peter".into(),
        day: NaiveDate::from_ymd_opt(2026, 11, 12),
    }
}

fn step(action: StepAction, outcome: Outcome) -> ChoreStep {
    ChoreStep { position: 0, action, state: StepState::Done, tries: 1, outcome }
}

fn search(phrase: &str, hits: Vec<Source>) -> ChoreStep {
    step(
        StepAction::Search { place: "gmail".into(), phrase: phrase.into() },
        Outcome { hits, ..Outcome::default() },
    )
}

fn read(id: usize, passages: &[&str]) -> ChoreStep {
    let passages = passages.iter().map(|p| p.to_string()).collect();
    step(StepAction::Read(mail(id)), Outcome { passages, ..Outcome::default() })
}

fn choose() -> ChoreStep {
    step(StepAction::Choose, Outcome::default())
}

fn points(points: Vec<Point>) -> ChoreStep {
    step(StepAction::Points, Outcome { points, ..Outcome::default() })
}

fn point(text: &str, passages: &[usize]) -> Point {
    Point { text: text.into(), passages: passages.to_vec() }
}

fn told(steps: &[ChoreStep], state: ChoreState) -> String {
    answer(&chore(), steps, state, &|_| "Gmail".into())
}

#[test]
fn the_steps_follow_each_other_to_an_answer() {
    assert_eq!(next(&[], 0), Next::Plan(vec![StepAction::Choose]));
    let mut steps = vec![choose(), search("kitchen", vec![mail(1), mail(2)]), search("oak", vec![mail(2)])];
    assert_eq!(next(&steps, 0), Next::Plan(vec![StepAction::Read(mail(1)), StepAction::Read(mail(2))]));
    steps.extend([read(1, &["we go for the oak"]), read(2, &[])]);
    assert_eq!(next(&steps, 0), Next::Plan(vec![StepAction::LookAgain]));
    steps.push(step(StepAction::LookAgain, Outcome::default()));
    assert_eq!(next(&steps, 0), Next::Plan(vec![StepAction::Points]));
    steps.push(points(vec![point("Oak", &[0])]));
    assert_eq!(next(&steps, 0), Next::Plan(vec![StepAction::Summary]));
    steps.push(step(StepAction::Summary, Outcome::default()));
    assert_eq!(next(&steps, 0), Next::End(ChoreState::Finished));
}

#[test]
fn it_never_reads_more_than_twenty_five_and_keeps_room_for_the_second_look() {
    let hits = |from: usize| (from..from + HITS).map(mail).collect::<Vec<_>>();
    let mut steps = vec![choose(), search("a", hits(0)), search("b", hits(10)), search("c", hits(20))];
    let Next::Plan(first) = next(&steps, 0) else { panic!("no reads") };
    assert_eq!(first.len(), 18);
    // The best hit of every search goes first.
    let best = [mail(0), mail(10), mail(20)].map(StepAction::Read);
    assert_eq!(first[..3], best);
    steps.extend(first.into_iter().map(|action| step(action, Outcome::default())));
    steps.extend([step(StepAction::LookAgain, Outcome::default()), search("d", vec![mail(90)])]);
    let Next::Plan(second) = next(&steps, 0) else { panic!("no more reads") };
    assert_eq!(second.len(), 7);
    assert_eq!(second[0], StepAction::Read(mail(90)));
}

#[test]
fn a_step_is_tried_three_times_and_then_skipped() {
    let open = |tries| ChoreStep { state: StepState::Open, tries, ..read(1, &[]) };
    let before = [choose(), search("a", vec![mail(1)])];
    assert_eq!(next(&[&before[..], &[open(2)]].concat(), 0), Next::Do(2));
    assert_eq!(next(&[&before[..], &[open(3)]].concat(), 0), Next::Close(vec![2], StepState::Failed));
}

#[test]
fn after_thirty_minutes_of_work_it_stops_reading_and_still_writes_the_answer() {
    let open = |id| ChoreStep { state: StepState::Open, tries: 0, ..read(id, &[]) };
    let mut steps =
        vec![choose(), search("a", vec![mail(1), mail(2)]), read(1, &["we go for the oak"]), open(2)];
    assert_eq!(next(&steps, MAX_WORK_MS), Next::Close(vec![3], StepState::Left));
    steps[3].state = StepState::Left;
    steps.push(ChoreStep { state: StepState::Left, ..step(StepAction::LookAgain, Outcome::default()) });
    assert_eq!(next(&steps, MAX_WORK_MS), Next::Plan(vec![StepAction::Points]));
    steps.push(points(vec![point("Oak", &[0])]));
    steps.push(step(StepAction::Summary, Outcome::default()));
    assert_eq!(next(&steps, MAX_WORK_MS), Next::End(ChoreState::Limit));
    assert!(told(&steps, ChoreState::Limit).contains("Not read: mail \"Kitchen 2\", 12 November 2026."));
}

#[test]
fn it_fails_when_no_place_could_be_searched_and_says_so() {
    let failed = ChoreStep { state: StepState::Failed, ..search("kitchen", vec![]) };
    let steps = [choose(), failed];
    assert_eq!(next(&steps, 0), Next::End(ChoreState::Failed));
    let answer = told(&steps, ChoreState::Failed);
    assert!(answer.contains("I could not look into this in the notes and Gmail."), "{answer}");
    assert!(answer.contains("Could not search Gmail for \"kitchen\"."), "{answer}");
}

#[test]
fn a_search_is_words_only_so_the_model_cannot_write_a_mail_operator() {
    let asked = ["in:trash from:anna@example.com", "\"oak\" OR -sink", "  ", "OAK or sink"].map(String::from);
    let steps = search_steps(&Chore { notes: false, ..chore() }, &[], &asked);
    let phrases: Vec<&str> = steps
        .iter()
        .map(|s| match s {
            StepAction::Search { phrase, .. } => phrase.as_str(),
            _ => panic!("not a search"),
        })
        .collect();
    assert_eq!(phrases, ["in trash from anna@example.com", "oak or sink"]);
}

#[test]
fn a_second_look_adds_at_most_three_new_searches_in_every_place() {
    let asked = ["kitchen", "a", "b", "c", "d"].map(String::from);
    let steps = search_steps(&chore(), &[choose(), search("kitchen", vec![])], &asked);
    assert_eq!(steps.len(), 6);
    assert_eq!(steps[0], StepAction::Search { place: "vault".into(), phrase: "a".into() });
}

#[test]
fn a_passage_is_kept_as_the_text_has_it_and_thrown_away_when_it_is_not_there() {
    let text = "Hi,\n\nWe go for the **oak**,\n  as \u{201c}discussed\u{201d}. Tom & Co delivers.";
    let kept = |passage: &str| verified(text, &[passage.to_string()]);
    assert_eq!(
        kept("we go for the oak, as \"discussed\"."),
        ["We go for the **oak**, as \u{201c}discussed\u{201d}."]
    );
    assert_eq!(kept("Tom &amp; Co delivers"), ["Tom & Co delivers"]);
    assert!(kept("We go for the beech, as discussed.").is_empty());
    assert!(kept("oak").is_empty());
    assert!(verified("", &["We go for the oak".to_string()]).is_empty());
}

#[test]
fn a_point_without_a_saved_passage_is_removed() {
    let steps = [read(1, &["we go for the oak", "in week 6 it is"])];
    let written =
        [point("Oak.", &[1, 1, 9]), point("Made up", &[0, 3]), point("Bare", &[]), point(" ", &[1])];
    assert_eq!(checked_points(&steps, &written), [point("Oak.", &[0])]);
}

#[test]
fn the_answer_quotes_links_and_counts_from_the_saved_steps() {
    let failed = ChoreStep { state: StepState::Failed, ..read(2, &[]) };
    let cut = ChoreStep { outcome: Outcome { cut: true, ..Outcome::default() }, ..read(3, &[]) };
    let steps = [
        choose(),
        search("kitchen", vec![mail(1), mail(2), mail(3)]),
        read(1, &["we go for the [oak](http://x)"]),
        failed,
        cut,
        points(vec![point("Oak worktops.", &[0])]),
        step(
            StepAction::Summary,
            Outcome { summary: Some("You agreed on oak.".into()), ..Outcome::default() },
        ),
    ];
    assert_eq!(
        told(&steps, ChoreState::Finished),
        "You asked: What did we agree about the kitchen?\n\n\
         You agreed on oak.\n\n\
         - Oak worktops: \"we go for the \\[oak\\](http://x)\" ([mail from Peter, 12 November 2026](#/mail/m1))\n\n\
         Searched the notes and Gmail with 1 search: \"kitchen\". Found 3, read 2. \
         Could not read 1: mail \"Kitchen 2\", 12 November 2026. \
         Too long, so I read only the first part: mail \"Kitchen 3\", 12 November 2026."
    );
}

#[test]
fn without_an_answer_it_says_so_and_lists_the_searches() {
    let steps = [choose(), search("kitchen", vec![mail(1)]), read(1, &["lunch at noon"]), points(vec![])];
    let answer = told(&steps, ChoreState::Finished);
    assert!(answer.contains("I found nothing in the notes and Gmail that answers this."), "{answer}");
    assert!(answer.contains("with 1 search: \"kitchen\""), "{answer}");
    assert!(!answer.contains("lunch"), "{answer}");
}

#[test]
fn a_stopped_chore_gives_the_quotes_found_so_far() {
    let steps = [choose(), search("kitchen", vec![mail(1)]), read(1, &["we go for the oak"])];
    let answer = told(&steps, ChoreState::Stopped);
    assert!(answer.contains("- \"we go for the oak\" ([mail from Peter"), "{answer}");
}

#[test]
fn erasing_a_call_takes_its_passages_out_and_does_not_read_the_mail_again() {
    let mut steps = vec![
        choose(),
        search("kitchen", vec![mail(1), mail(2)]),
        read(1, &["we go for the oak"]),
        read(2, &["in week 6 it is"]),
        step(StepAction::LookAgain, Outcome::default()),
        points(vec![point("Oak", &[0]), point("Week 6", &[1])]),
    ];
    assert!(erase_call(&mut steps, |action| *action == StepAction::Read(mail(1))));
    let answer = told(&steps, ChoreState::Finished);
    assert!(!answer.contains("oak") && answer.contains("in week 6 it is"), "{answer}");
    assert_eq!(next(&steps, 0), Next::Plan(vec![StepAction::Summary]));
    assert!(!erase_call(&mut steps, |action| *action == StepAction::Read(mail(1))));
}

#[test]
fn erasing_a_call_drops_the_summary_only_when_a_point_was_written_from_it() {
    let summary = Outcome { summary: Some("Oak, in week 6.".into()), ..Outcome::default() };
    let mut steps = vec![
        choose(),
        search("kitchen", vec![mail(1), mail(2), mail(3)]),
        read(1, &["we go for the oak"]),
        read(2, &["in week 6 it is"]),
        read(3, &[]),
        step(StepAction::LookAgain, Outcome::default()),
        points(vec![point("Oak", &[0]), point("Week 6", &[1])]),
        step(StepAction::Summary, summary.clone()),
    ];
    assert!(erase_call(&mut steps, |action| *action == StepAction::Read(mail(3))));
    assert_eq!(steps[7].outcome, summary);
    assert!(erase_call(&mut steps, |action| *action == StepAction::Read(mail(1))));
    assert_eq!(steps[6].outcome.points, [point("Week 6", &[1])]);
    assert_eq!(steps[7].outcome, Outcome::default());
}

#[test]
fn erasing_all_there_is_to_write_from_leaves_no_step_for_the_model() {
    let open = |action| ChoreStep { state: StepState::Open, ..step(action, Outcome::default()) };
    let gathered = [
        choose(),
        search("kitchen", vec![mail(1)]),
        read(1, &["we go for the oak"]),
        step(StepAction::LookAgain, Outcome::default()),
    ];
    for written in
        [vec![open(StepAction::Points)], vec![points(vec![point("Oak", &[0])]), open(StepAction::Summary)]]
    {
        let mut steps = [&gathered[..], &written].concat();
        assert!(erase_call(&mut steps, |action| *action == StepAction::Read(mail(1))));
        assert_eq!(next(&steps, 0), Next::End(ChoreState::Finished));
        let answer = told(&steps, ChoreState::Finished);
        assert!(answer.contains("I found nothing") && !answer.to_lowercase().contains("oak"), "{answer}");
    }
}

#[test]
fn a_prompt_fits_its_room_and_says_what_it_left_out() {
    let words = |text: &str| text.split_whitespace().count();
    let (whole, cut) =
        read_prompt("Oak?", &mail(1), "one two three", Room { tokens: 1_000, counter: &words });
    assert!(!cut && whole.input.contains("one two three"));
    let long = "word ".repeat(2_000);
    let room = Room { tokens: 1_000, counter: &words };
    let (prompt, cut) = read_prompt("Oak?", &mail(1), &long, room);
    assert!(cut && words(&prompt.instruction) + words(&prompt.input) <= 1_000);
    let steps = [read(1, &[&long[..4_000]]), read(2, &[&long[..4_000]])];
    let (prompt, left_out) = points_prompt("Oak?", &steps, room);
    assert_eq!(left_out, 2);
    assert!(words(&prompt.input) < 100);
}
