//! What the person does with a review's notes in the reader. Replies,
//! Done, Won't fix and Reopen wait on this computer as drafts, with the
//! person's new notes on the same document, until one Send sends them all
//! as one round through the input gate.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use alfonso_core::gate::{Gate, Operation};
use alfonso_core::panes::review_send::{FIX_ITEM, REPLY_REMOVED, sent_line};
use alfonso_core::wire::Op;
use alfonso_core::wire::notes::Notes;
use alfonso_core::wire::reviews::{MarkState, NotSent, Note, Reply, Sent};
use rune::{Env, Key, KeyEvent, Mods, Runtime};
use serde_json::{Value, json};

use super::drafts::field_key;
use super::{note_key, scroll_key};
use crate::screen_tests::{click, rect_of, settle, top_of};
use crate::state::{App, Options};

mod checks;

const REVIEW: &str = "rv_documents_newer";
const READER: u64 = 2;
const SEND: &str = "reader-2-send";

struct Config {
    root: PathBuf,
}

impl Config {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "alfonso-seen-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        ));
        Self { root }
    }

    fn file(&self) -> PathBuf {
        self.root.join("reviews-seen.json")
    }

    fn drafts(&self) -> PathBuf {
        self.root.join(alfonso_core::drafts::FILE)
    }
}

impl Drop for Config {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// A round that left the window: the operation its press authorized, the
/// daemon operation, and its params.
type Round = (Operation, Op, Value);
type Rounds = Rc<RefCell<Vec<Round>>>;

fn opened(config: &Config, scripted: bool, height: f32) -> Runtime<App> {
    let cfg = config.root.clone();
    let options = Options {
        sample: true,
        ..Options::default()
    };
    let _ = crate::state::OPTIONS.set(options.clone());
    crate::app()
        .init(move || {
            let mut s = App::with_config(options, Some(&cfg), scripted);
            *s.windows.first_mut().gate = Gate::settled(crate::gate::now(&s));
            if scripted {
                s.windows.first_mut().gate.look_only();
            }
            s
        })
        .headless_runtime((1728., height), Env::new(false, 1.))
}

/// Answers each round the window sends with the next of `answers`, as
/// Prefrontal would, and records what was sent.
fn answer(rt: &mut Runtime<App>, answers: Vec<Result<Sent, NotSent>>) -> Rounds {
    let rounds = Rounds::default();
    let seen = rounds.clone();
    let mut answers: VecDeque<_> = answers.into();
    rt.update(move |s, _| {
        crate::panes::document::notes::answer_rounds(
            s,
            Box::new(move |operation, op, body| {
                let params = serde_json::from_slice::<Value>(&body).unwrap()["params"].clone();
                seen.borrow_mut().push((operation.clone(), op, params));
                answers
                    .pop_front()
                    .expect("an unexpected round left the window")
            }),
        );
    });
    rounds
}

fn window(height: f32) -> (Runtime<App>, Config) {
    let config = Config::new();
    let mut rt = opened(&config, false, height);
    rt.update(|s, _| crate::reader_scene(s, REVIEW));
    settle(&mut rt, 3);
    focus(&mut rt);
    (rt, config)
}

fn note(rt: &Runtime<App>) -> Note {
    rt.state.data.reviews.by_id[REVIEW]
        .detail
        .as_ref()
        .unwrap()
        .notes[0]
        .clone()
}

/// The person's drafts on the review's document, as the drafts file keeps
/// them.
fn drafts(rt: &Runtime<App>) -> Option<Notes> {
    let detail = rt.state.data.reviews.by_id[REVIEW].detail.as_ref()?;
    let on = super::on_review(&rt.state, detail)?;
    rt.state.drafts.notes(&on.key).cloned()
}

/// Prefrontal's answer to a round that replied `reply` to the first note
/// and marked it done: the review as it then stands.
fn taken(rt: &Runtime<App>, reply: &str) -> Result<Sent, NotSent> {
    let mut detail = rt.state.data.reviews.by_id[REVIEW].detail.clone().unwrap();
    let first = &mut detail.notes[0];
    first.state = "done".into();
    first.replies.push(Reply {
        id: "r9".into(),
        agent: false,
        text: reply.into(),
        at: 0,
    });
    Ok(Sent {
        review: REVIEW.into(),
        notes: Default::default(),
        replies: vec![("n1".into(), "r9".into())],
        states: vec![("n1".into(), "done".into())],
        round: None,
        replayed: false,
        detail: Some(Box::new(detail)),
    })
}

fn close_note(rt: &mut Runtime<App>) {
    let note = Note {
        state: "done".into(),
        ..note(rt)
    };
    rt.update(move |s, _| {
        s.data.reviews.apply_note(REVIEW, note);
        s.panes.reader.notes.pick(REVIEW, "n1");
    });
    rt.frame(0.);
}

fn focus(rt: &mut Runtime<App>) {
    rt.update(|_, tx| tx.focus(crate::holder::pane_key(READER), false));
    rt.frame(0.);
}

fn key(rt: &mut Runtime<App>, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
    rt.frame(0.);
}

fn letter(rt: &mut Runtime<App>, letter: &str) {
    key(rt, Key::Text(letter.into()), Mods::default());
}

fn enter(rt: &mut Runtime<App>) {
    key(rt, Key::Enter, Mods::default());
}

fn control(rt: &mut Runtime<App>, name: &str) {
    let rect = rect_of(rt, name).unwrap_or_else(|| panic!("missing control {name}"));
    click(rt, rect);
}

/// Writes `words` as a reply to the picked note: Return opens the field
/// under it, and Return again adds the reply to the thread as a draft.
fn reply(rt: &mut Runtime<App>, words: &str) {
    enter(rt);
    settle(rt, 2);
    assert!(
        rect_of(rt, &field_key(READER)).is_some(),
        "Return opens the reply field"
    );
    letter(rt, words);
    enter(rt);
    settle(rt, 2);
}

#[test]
fn next_and_previous_outline_and_reveal_a_note_and_a_click_picks_it() {
    let (mut rt, _config) = window(480.);
    let card = |rt: &Runtime<App>, id| {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(&note_key(READER, id)))
            .unwrap()
    };
    let viewport = rect_of(&rt, &scroll_key(READER)).unwrap();
    let bottom = viewport[1] + viewport[3];
    assert!(
        card(&rt, "n2").rect[1] + card(&rt, "n2").rect[3] > bottom,
        "n2 starts partly out of sight"
    );
    assert!(card(&rt, "n1").item_selected);
    let original = card(&rt, "n1").border_color;
    letter(&mut rt, "n");
    // Rune fades the border of a card already in sight to its new colour, so
    // the colours are read once they rest.
    settle(&mut rt, 60);
    let second = card(&rt, "n2");
    assert!(second.item_selected);
    assert!(second.rect[1] >= viewport[1] && second.rect[1] + second.rect[3] <= bottom + 1.);
    assert_eq!(second.border_color, original);
    assert_ne!(card(&rt, "n1").border_color, original);
    letter(&mut rt, "p");
    assert!(card(&rt, "n1").item_selected);
    let [x, y, w, _] = card(&rt, "n2").rect;
    click(&mut rt, [x, y, w, 6.]);
    assert!(card(&rt, "n2").item_selected);
}

#[test]
fn a_held_review_button_cannot_send_replacement_words() {
    let (mut rt, _config) = window(1080.);
    let answered = taken(&rt, "Friday");
    let rounds = answer(&mut rt, vec![answered]);
    reply(&mut rt, "Monday");
    letter(&mut rt, "d");
    settle(&mut rt, 3);
    let rect = rect_of(&rt, SEND).unwrap();
    let [x, y, w, h] = rect;
    let (x, y) = (x + w / 2., y + h / 2.);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(0.);
    rt.update(|s, tx| {
        let detail = s.data.reviews.by_id[REVIEW].detail.as_ref().unwrap();
        let on = super::on_review(s, detail).unwrap();
        assert!(crate::panes::document::notes::change_drafts(
            s,
            tx.window_key(),
            &on.key,
            &on.subject,
            |notes| {
                let id = notes.replies[0].id.clone();
                notes.edit_reply(&id, "Friday")
            }
        ));
    });
    settle(&mut rt, 3);
    assert_eq!(rect_of(&rt, SEND), Some(rect));
    rt.pointer_up(x, y);
    settle(&mut rt, 2);
    assert!(
        rounds.borrow().is_empty(),
        "the old press sent the edited round"
    );
    assert_eq!(drafts(&rt).unwrap().replies[0].text, "Friday");
    click(&mut rt, [rect[0] + 9., rect[1], rect[2], rect[3]]);
    settle(&mut rt, 2);
    assert_eq!(rounds.borrow().len(), 1);
    assert_eq!(rounds.borrow()[0].2["replies"][0]["text"], "Friday");
}

/// A reply that is still being written stays when Reply is pressed on
/// another note, when the pane shows another review, and at a quit.
#[test]
fn a_reply_still_being_written_stays_as_a_draft() {
    let (mut rt, _config) = window(1080.);
    let words = |rt: &Runtime<App>| -> Vec<(String, String)> {
        let held = drafts(rt).map(|notes| notes.replies).unwrap_or_default();
        held.into_iter().map(|r| (r.note, r.text)).collect()
    };
    let unfinished = |rt: &Runtime<App>| {
        crate::unfinished::list(&rt.state).contains(&alfonso_core::app_update::Unfinished::Form)
    };
    let write = |rt: &mut Runtime<App>, note: &str, said: &str| {
        let note = note.to_owned();
        rt.update(move |s, tx| {
            let detail = s.data.reviews.by_id[REVIEW].detail.as_ref().unwrap();
            let on = super::on_review(s, detail).unwrap();
            super::drafts::reply(s, READER, on, &note, tx);
        });
        settle(rt, 2);
        letter(rt, said);
    };
    write(&mut rt, "n1", "Half a thou");
    assert!(unfinished(&rt));
    assert!(words(&rt).is_empty());
    write(&mut rt, "n2", "And another");
    let first = ("n1".to_owned(), "Half a thou".to_owned());
    assert_eq!(words(&rt), std::slice::from_ref(&first));
    rt.update(crate::placement::quit);
    let second = ("n2".to_owned(), "And another".to_owned());
    assert_eq!(words(&rt), [first, second]);
    assert!(!unfinished(&rt));
}

/// Closing the first window beside another leaves Rune with that window
/// hidden, and Rune runs the app's quit in it. The words still being written
/// in the window that is open reach the disk all the same, whether the person
/// quits or closes that window too, which quits the app.
#[test]
fn a_quit_keeps_a_half_written_reply_once_the_first_window_has_closed() {
    use rune::{CloseResponse, QuitReason, QuitResponse};

    for by_closing in [false, true] {
        let config = Config::new();
        let folder = config.root.clone();
        let options = Options {
            sample: true,
            ..Options::default()
        };
        let _ = crate::state::OPTIONS.set(options.clone());
        // The app as a real start puts it together, with its close and quit.
        let file = crate::placement::WindowFile::default();
        let mut rt = crate::placement::start(crate::app(), file, &[], false)
            .init(move || App::with_config(options, Some(&folder), false))
            .headless_runtime((1728., 1080.), Env::new(false, 1.));
        rt.update(|s, _| crate::reader_scene(s, REVIEW));
        settle(&mut rt, 3);
        rt.update(crate::windows::new_window);
        let second = rt.shared_window_keys()[0].to_owned();
        assert_eq!(rt.request_close(), CloseResponse::Close);

        rt.with_window(&second, |window| {
            window.update(|s, tx| {
                let which = tx.window_key();
                assert!(!s.windows.has(crate::state::FIRST));
                let place = crate::panes::artifacts::place_key(s, which);
                let artifacts = &mut s.windows.get_mut(which).panes.artifacts;
                artifacts.pick(&place, REVIEW);
            });
            settle(window, 3);
            window.update(|s, tx| {
                let detail = s.data.reviews.by_id[REVIEW].detail.as_ref().unwrap();
                let on = super::on_review(s, detail).unwrap();
                super::drafts::reply(s, READER, on, "n1", tx);
            });
            settle(window, 2);
            letter(window, "Half a thou");
        })
        .expect("the second window is open");
        let saved = || std::fs::read_to_string(config.drafts()).unwrap_or_default();
        assert!(!saved().contains("Half a thou"), "only the quit saves it");

        if by_closing {
            assert!(!rt.request_close_window(&second));
            assert!(
                !saved().contains("Half a thou"),
                "a deferred close saves nothing"
            );
            rt.update(|s, _| s.gate_clock += 1.);
            assert!(rt.request_close_window(&second));
        } else {
            assert_eq!(rt.request_quit(QuitReason::User), QuitResponse::Defer);
            assert!(
                !saved().contains("Half a thou"),
                "a deferred quit saves nothing"
            );
            rt.update(|s, _| s.gate_clock += 1.);
        }
        assert_eq!(rt.request_quit(QuitReason::User), QuitResponse::Quit);
        assert!(
            saved().contains("Half a thou"),
            "closed by hand: {by_closing}, saved: {}",
            saved()
        );
    }
}

/// A file can have several reviews. A reply waiting on another of them
/// keeps none back here, isn't counted here, and doesn't go from here.
#[test]
fn a_reply_waiting_on_another_review_neither_blocks_nor_joins_this_one() {
    let (mut rt, _config) = window(1080.);
    let answered = taken(&rt, "Here.");
    let rounds = answer(&mut rt, vec![answered]);
    rt.update(|s, tx| {
        let detail = s.data.reviews.by_id[REVIEW].detail.as_ref().unwrap();
        let on = super::on_review(s, detail).unwrap();
        assert!(crate::panes::document::notes::change_drafts(
            s,
            tx.window_key(),
            &on.key,
            &on.subject,
            |notes| notes.reply("rv_other", "n1", "Elsewhere.", 1).is_some()
        ));
    });
    settle(&mut rt, 2);
    assert!(top_of(&rt, "Elsewhere.").is_none());
    assert!(rect_of(&rt, SEND).is_none(), "nothing waits on this review");
    reply(&mut rt, "Here.");
    assert!(top_of(&rt, "Here.").is_some(), "Add reply did nothing");
    assert!(top_of(&rt, "1 reply not sent").is_some());
    control(&mut rt, SEND);
    settle(&mut rt, 3);
    let rounds = rounds.borrow();
    assert_eq!(rounds.len(), 1);
    assert_eq!(rounds[0].0.choice, "1 reply");
    assert_eq!(rounds[0].2["review"], REVIEW);
    assert_eq!(rounds[0].2["replies"].as_array().unwrap().len(), 1);
    assert_eq!(rounds[0].2["replies"][0]["text"], "Here.");
    let left = drafts(&rt).unwrap().replies;
    assert_eq!((left.len(), left[0].review.as_str()), (1, "rv_other"));
}

#[test]
fn a_reply_and_a_mark_wait_as_drafts_and_go_in_one_send_through_the_gate() {
    let (mut rt, _config) = window(1080.);
    let answered = taken(&rt, "Then say why.");
    let rounds = answer(&mut rt, vec![answered]);
    reply(&mut rt, "Then say why.");
    assert!(
        rect_of(&rt, &field_key(READER)).is_none(),
        "Add reply closes the field"
    );
    assert!(top_of(&rt, "Then say why.").is_some());
    letter(&mut rt, "d");
    assert!(top_of(&rt, "\u{b7} not sent").is_some(), "Done waits");
    assert!(top_of(&rt, "1 reply and 1 mark not sent").is_some());
    assert!(rounds.borrow().is_empty(), "nothing is sent before Send");
    let waiting = drafts(&rt).expect("the drafts file keeps both");
    assert_eq!(waiting.replies.len(), 1);
    assert_eq!(waiting.marks[0].state, MarkState::Done);

    control(&mut rt, SEND);
    settle(&mut rt, 3);
    {
        let rounds = rounds.borrow();
        assert_eq!(rounds.len(), 1, "one send");
        let (operation, op, params) = &rounds[0];
        assert_eq!(operation.kind, "review.round");
        assert_eq!(operation.choice, "1 reply and 1 mark");
        assert_eq!(*op, Op::CoreReviewRound);
        assert_eq!(params["review"], REVIEW);
        assert_eq!(
            params["replies"],
            json!([{ "note": "n1", "text": "Then say why." }])
        );
        assert_eq!(params["states"], json!([{ "note": "n1", "state": "done" }]));
        assert!(
            params.get("notes").is_none(),
            "no new note, so no new round"
        );
    }
    assert!(drafts(&rt).is_none(), "the round took every draft");
    let line = sent_line("the Fonso", Some(rt.state.app_clock_ms()), rt.state.zone());
    assert!(top_of(&rt, &line).is_some(), "{line}");
    assert!(top_of(&rt, "Not sent").is_none());
    assert!(
        rect_of(&rt, "reader-2-reopen-n1").is_some(),
        "the note reads as done from the answer"
    );
    assert!(
        top_of(&rt, "Then say why.").is_some(),
        "the reply is in the thread"
    );
}

#[test]
fn a_refused_reply_says_why_under_it_and_every_draft_is_kept() {
    let (mut rt, _config) = window(1080.);
    let rounds = answer(
        &mut rt,
        vec![Err(NotSent::RefusedItem {
            part: "replies".into(),
            index: 0,
            code: "note_not_found".into(),
            reason: "This note is gone.".into(),
        })],
    );
    reply(&mut rt, "Thanks.");
    letter(&mut rt, "d");
    control(&mut rt, SEND);
    settle(&mut rt, 3);
    assert_eq!(rounds.borrow().len(), 1);
    assert!(top_of(&rt, REPLY_REMOVED).is_some());
    assert!(top_of(&rt, FIX_ITEM).is_some());
    let kept = drafts(&rt).expect("a refused round keeps every draft");
    assert_eq!((kept.replies.len(), kept.marks.len()), (1, 1));
    assert!(
        kept.round.is_none(),
        "nothing waits to be sent again by itself"
    );
    settle(&mut rt, 12);
    assert_eq!(rounds.borrow().len(), 1, "the refusal was not retried");
    // Deleting the reply clears its refusal; the mark still waits.
    control(&mut rt, &format!("reader-2-delete-{}", kept.replies[0].id));
    assert!(top_of(&rt, REPLY_REMOVED).is_none());
    assert!(top_of(&rt, FIX_ITEM).is_none());
    assert!(top_of(&rt, "1 mark not sent").is_some());
}

#[test]
fn done_and_reopen_wait_as_marks_and_undo_takes_them_back_by_button_and_key() {
    let (mut rt, _config) = window(1080.);
    control(&mut rt, "reader-2-done-n1");
    assert_eq!(drafts(&rt).unwrap().marks[0].state, MarkState::Done);
    assert!(
        rect_of(&rt, "reader-2-reply-n1").is_none() && rect_of(&rt, "reader-2-done-n1").is_none(),
        "a marked note offers only Undo"
    );
    control(&mut rt, "reader-2-undo-n1");
    assert!(drafts(&rt).is_none(), "Undo leaves nothing to send");
    focus(&mut rt);
    letter(&mut rt, "d");
    assert!(drafts(&rt).is_some());
    letter(&mut rt, "u");
    assert!(drafts(&rt).is_none(), "u takes the mark back");

    close_note(&mut rt);
    letter(&mut rt, "d");
    assert!(drafts(&rt).is_none(), "a done note can't be marked done");
    letter(&mut rt, "o");
    assert_eq!(drafts(&rt).unwrap().marks[0].state, MarkState::Open);
}

#[test]
fn wont_fix_asks_why_and_waits_with_its_reason_until_undo() {
    let (mut rt, _config) = window(1080.);
    letter(&mut rt, "f");
    assert!(top_of(&rt, "Mark the note won\u{2019}t fix").is_some());
    control(&mut rt, "note-send");
    assert!(
        top_of(&rt, "Say why it won\u{2019}t be fixed.").is_some(),
        "an empty reason asks for one"
    );
    letter(&mut rt, "  The spelling is intentional.  ");
    enter(&mut rt);
    settle(&mut rt, 2);
    assert!(rt.state.windows.first().dialog.is_none());
    let mark = drafts(&rt).unwrap().marks[0].clone();
    assert_eq!(mark.state, MarkState::WontFix);
    assert_eq!(mark.reason.as_deref(), Some("The spelling is intentional."));
    control(&mut rt, "reader-2-undo-n1");
    assert!(drafts(&rt).is_none(), "Undo drops the reason with the mark");
}

#[test]
fn escape_closes_the_reply_field_and_keeps_nothing() {
    let (mut rt, _config) = window(1080.);
    enter(&mut rt);
    settle(&mut rt, 2);
    letter(&mut rt, "Not this.");
    key(&mut rt, Key::Escape, Mods::default());
    settle(&mut rt, 2);
    assert!(rect_of(&rt, &field_key(READER)).is_none());
    assert!(drafts(&rt).is_none());
    // An empty reply is never added.
    enter(&mut rt);
    settle(&mut rt, 2);
    enter(&mut rt);
    assert!(rect_of(&rt, &field_key(READER)).is_some());
    assert!(drafts(&rt).is_none());
}

// The person's own send chord, with the physical Return key behind it,
// sends at once; pressed again, it finds nothing left to send.
#[test]
fn command_return_sends_like_send_and_nothing_is_sent_twice() {
    use crate::panes::document::notes::check_support::physical_send_chord;
    let (mut rt, _config) = window(1080.);
    let answered = taken(&rt, "Once.");
    let rounds = answer(&mut rt, vec![answered]);
    reply(&mut rt, "Once.");
    letter(&mut rt, "d");
    physical_send_chord(&mut rt, false);
    physical_send_chord(&mut rt, false);
    settle(&mut rt, 3);
    control(&mut rt, "reader-2-reopen-n1");
    assert_eq!(rounds.borrow().len(), 1, "one round left the window");
}

#[test]
fn send_without_the_gates_pass_sends_nothing() {
    let (mut rt, _config) = window(1080.);
    let rounds = answer(&mut rt, Vec::new());
    letter(&mut rt, "d");
    rt.update(|s, _| *s.windows.first_mut().gate = Gate::just_activated(crate::gate::now(s)));
    control(&mut rt, SEND);
    settle(&mut rt, 2);
    assert!(rounds.borrow().is_empty(), "an unsettled window sent");
    assert!(drafts(&rt).is_some(), "the mark still waits");
}

#[test]
fn drafts_written_in_the_reader_survive_a_restart() {
    let (mut rt, config) = window(1080.);
    reply(&mut rt, "Still here.");
    letter(&mut rt, "d");
    rt.update(|s, _| s.drafts.flush_pending(false));
    drop(rt);
    let mut again = opened(&config, false, 1080.);
    again.update(|s, _| crate::reader_scene(s, REVIEW));
    settle(&mut again, 3);
    let kept = drafts(&again).expect("the drafts file brought them back");
    assert_eq!(kept.replies[0].text, "Still here.");
    assert_eq!(kept.marks[0].state, MarkState::Done);
    assert!(top_of(&again, "Still here.").is_some());
    assert!(top_of(&again, "1 reply and 1 mark not sent").is_some());
}

fn unseen(rt: &Runtime<App>) -> bool {
    let key = crate::panes::artifacts::place_key(&rt.state, crate::state::FIRST);
    let summary = rt.state.data.artifacts.by_agent[&key]
        .rows
        .iter()
        .find(|row| row.id == REVIEW)
        .unwrap()
        .review
        .as_ref()
        .unwrap();
    rt.state.data.seen_reviews.new_replies(summary)
}

fn pick_review(rt: &mut Runtime<App>) {
    control(rt, "artifact-1-rv_documents_newer");
    settle(rt, 3);
}

#[test]
fn showing_a_review_clears_new_replies_and_saves_the_seen_time() {
    let config = Config::new();
    let mut rt = opened(&config, false, 1080.);
    rt.update(|s, _| crate::artifact_scenes::unseen(s));
    settle(&mut rt, 3);
    assert!(unseen(&rt));
    assert!(top_of(&rt, "NEW REPLIES").is_some());
    assert!(
        !config.file().exists(),
        "only a review shown in the reader is seen"
    );
    pick_review(&mut rt);
    assert!(!unseen(&rt));
    assert!(top_of(&rt, "NEW REPLIES").is_none());
    assert_eq!(
        serde_json::from_slice::<Value>(&std::fs::read(config.file()).unwrap()).unwrap(),
        json!({REVIEW: rt.state.model.now})
    );
    let mut reopened = opened(&config, false, 1080.);
    reopened.update(|s, _| crate::artifact_scenes::unseen(s));
    settle(&mut reopened, 2);
    assert!(
        !unseen(&reopened),
        "the new window reads the saved seen time"
    );
    assert!(top_of(&reopened, "NEW REPLIES").is_none());
}

#[test]
fn a_window_that_only_looks_marks_nothing_seen_keeps_nothing_and_sends_nothing() {
    let config = Config::new();
    let mut rt = opened(&config, true, 1080.);
    let rounds = answer(&mut rt, Vec::new());
    rt.update(|s, _| crate::artifact_scenes::unseen(s));
    settle(&mut rt, 2);
    pick_review(&mut rt);
    assert!(unseen(&rt), "a script marked the review seen");
    focus(&mut rt);
    letter(&mut rt, "d");
    enter(&mut rt);
    letter(&mut rt, "A script's reply");
    enter(&mut rt);
    key(&mut rt, Key::Escape, Mods::default());
    letter(&mut rt, "f");
    letter(&mut rt, "A script's reason");
    // The reason's form opens unless a mark already hides Won't fix.
    if let Some(mark) = rect_of(&rt, "note-send") {
        click(&mut rt, mark);
    }
    key(&mut rt, Key::Escape, Mods::default());
    focus(&mut rt);
    key(
        &mut rt,
        Key::Enter,
        Mods {
            cmd: true,
            ..Mods::default()
        },
    );
    settle(&mut rt, 2);
    assert!(drafts(&rt).is_none(), "a script kept a draft");
    assert!(rect_of(&rt, SEND).is_none(), "nothing waits to be sent");
    assert!(rounds.borrow().is_empty());
    assert!(!config.file().exists());
    assert!(!config.drafts().exists());
}

#[test]
fn the_artifacts_place_at_rest_requests_no_frame() {
    let (mut rt, _config) = window(1080.);
    rt.update(|s, _| s.model.agents.clear());
    settle(&mut rt, 48);
    assert_eq!(rt.state.view_of(crate::state::FIRST).title(), "Artifacts");
    assert!(
        !rt.frame(1. / 60.),
        "the idle Artifacts place requested a frame"
    );
}

#[test]
fn done_after_the_note_closed_elsewhere_acts_on_the_note_as_shown() {
    use crate::screen_tests::pane_cells::{after_change, assert_kept};
    let (mut rt, _config) = window(1080.);
    let done = rect_of(&rt, "reader-2-done-n1").expect("Done is offered");
    assert_kept(&mut rt);
    // A read that finds the note closed elsewhere.
    let closed = Note {
        state: "done".into(),
        ..note(&rt)
    };
    let built = after_change(&mut rt, move |s| {
        s.data.reviews.apply_note(REVIEW, closed);
    });
    assert!(
        built.contains(&READER),
        "the read did not build the Reader again: {built:?}"
    );
    assert!(
        rect_of(&rt, "reader-2-done-n1").is_none(),
        "Done is still offered"
    );
    let centre = (done[0] + done[2] / 2., done[1] + done[3] / 2.);
    // Where Done was, the closed note may offer Reopen; once pressed, its
    // waiting mark hides the note's actions.
    let reopen_there = rect_of(&rt, "reader-2-reopen-n1").is_some_and(|[x, y, w, h]| {
        centre.0 >= x && centre.0 <= x + w && centre.1 >= y && centre.1 <= y + h
    });
    click(&mut rt, done);
    let marks: Vec<MarkState> = drafts(&rt)
        .map(|notes| notes.marks.iter().map(|mark| mark.state).collect())
        .unwrap_or_default();
    if reopen_there {
        assert_eq!(marks, [MarkState::Open]);
    } else {
        assert!(marks.is_empty(), "a closed note was marked done: {marks:?}");
    }
}
