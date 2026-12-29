//! Real editors with a scratch configuration folder and no daemon connection.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use alfonso_core::drafts::ask_key;
use alfonso_core::gate::Gate;
use alfonso_core::views::Component;
use alfonso_core::wire::{outbox, unsent};
use rune::{Env, Key, Runtime};
use serde_json::{Value, json};

use super::{press_key, press_return, press_text, rect_of, settle, top_of};
use crate::state::{self, App, Options};

const ROOM: &str = "rm_verified_words";
const ANSWER: &str = "ask-own-words";
const QUESTION: &str = "ask-question-field";

mod first_chat;

struct Config {
    dir: PathBuf,
}

impl Config {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "alfonso-draft-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Self { dir }
    }

    fn file(&self) -> PathBuf {
        self.dir.join("drafts.json")
    }

    fn contents(&self) -> Value {
        serde_json::from_slice(&std::fs::read(self.file()).unwrap()).unwrap()
    }

    fn seed(&self, value: Value) {
        std::fs::write(self.file(), serde_json::to_vec_pretty(&value).unwrap()).unwrap();
    }

    fn window(&self, scripted: bool) -> Runtime<App> {
        self.open(scripted, None)
    }

    fn open(&self, scripted: bool, recorded: Option<String>) -> Runtime<App> {
        let _ = state::OPTIONS.set(Options {
            sample: true,
            ..Options::default()
        });
        let options = Options {
            sample: true,
            recorded,
            ..Options::default()
        };
        let config = self.dir.clone();
        let mut rt = crate::app()
            .init(move || {
                let mut s = App::with_config(options, Some(&config), scripted);
                if scripted {
                    s.windows.first_mut().gate.look_only();
                }
                s
            })
            .headless_runtime((1728., 1080.), Env::new(false, 1.));
        rt.frame(0.);
        rt
    }
}

impl Drop for Config {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

fn agents(rt: &Runtime<App>) -> Vec<String> {
    crate::rail::order(&rt.state.model, None)
        .iter()
        .map(|agent| agent.id.clone())
        .collect()
}

fn show_chat(rt: &mut Runtime<App>, agent: &str) {
    rt.update(|s, tx| {
        s.close_dialog(tx.window_key());
        s.show_alone(agent.to_string());
        tx.blur();
    });
    settle(rt, 2);
}

fn show_room(rt: &mut Runtime<App>) -> u64 {
    rt.update(|s, tx| {
        crate::live_room_posts_readings(s);
        crate::pane_alone(s, Component::Room);
        tx.blur();
    });
    settle(rt, 3);
    rt.state.room_posts_shown(crate::state::FIRST)[0]
}

fn show_ask(rt: &mut Runtime<App>) -> String {
    rt.update(|s, _| crate::ask_scene(s, crate::AskScene::Plain));
    settle(rt, 3);
    let Some(crate::dialog::Dialog::Ask(opened)) = &*rt.state.windows.first().dialog else {
        panic!("the ask is open")
    };
    opened.id.clone()
}

fn focus(rt: &mut Runtime<App>, key: &str) {
    assert!(rect_of(rt, key).is_some(), "the field is drawn: {key}");
    rt.update(|_, tx| tx.focus(key, false));
    rt.frame(0.);
}

fn type_words(rt: &mut Runtime<App>, key: &str, words: &str) {
    focus(rt, key);
    press_text(rt, words);
}

fn chat_box() -> String {
    crate::chat::pane::prompt_key(2)
}

fn room_box(pane: u64) -> String {
    crate::panes::room_posts::words_key(pane, ROOM)
}

#[test]
fn letters_after_click_in_room_go_to_the_draft() {
    for initial in ["", "Existing draft: "] {
        for words in super::AFTER_CLICK_WORDS {
            let mut rt = super::window_of((1728., 1080.));
            let pane = show_room(&mut rt);
            let key = crate::holder::pane_key(pane);
            if !initial.is_empty() {
                type_words(&mut rt, &room_box(pane), initial);
                press_key(&mut rt, Key::Home);
                press_key(&mut rt, Key::Escape);
            }
            let tree = rt.state.view_of(state::FIRST).root.clone();
            let [x, y, _, _] = rect_of(&rt, &key).unwrap();
            super::click(&mut rt, [x + 12., y + 12., 0., 0.]);
            assert_eq!(super::keyboard_at(&rt), Some(key));
            super::type_without_a_frame(&mut rt, words);
            let draft = crate::panes::room_posts::mention_field(&rt.state, ROOM).unwrap();
            assert_eq!(draft.text, format!("{initial}{words}"));
            assert!(draft.quotes.is_empty());
            assert!(super::focused_editor(&rt, &room_box(pane)));
            assert_eq!(rt.state.view_of(state::FIRST).root, tree);
            assert!(!rt.state.windows.first().layout.on);
            assert!(rt.state.windows.first().dialog.is_none());
            assert!(rt.state.data.room_writes.pending(ROOM).is_empty());
        }
    }
}

fn caret(rt: &Runtime<App>) -> [usize; 2] {
    rt.elements()
        .iter()
        .find_map(|element| element.edit_range)
        .expect("the editor has focus")
}

#[test]
fn keyboard_selection_in_the_chat_and_ask_fields_still_edits_their_own_text() {
    use rune::Mods;

    let mut rt = super::window_of((1728., 1080.));
    let agent = agents(&rt).remove(0);
    show_chat(&mut rt, &agent);
    for field in [chat_box(), QUESTION.to_owned()] {
        if field == QUESTION {
            show_ask(&mut rt);
        }
        type_words(&mut rt, &field, "abc");
        assert_eq!(caret(&rt), [3, 3]);
        super::press_with(
            &mut rt,
            Key::Left,
            Mods {
                shift: true,
                ..Mods::default()
            },
        );
        assert_eq!(caret(&rt), [3, 2]);
        press_text(&mut rt, "!");
        assert_eq!(caret(&rt), [3, 3]);
        assert!(
            top_of(&rt, "ab!").is_some(),
            "the selected letter in {field} was not replaced"
        );
    }
}

fn append_at_end(rt: &mut Runtime<App>, key: &str, previous: &str) {
    focus(rt, key);
    assert_eq!(caret(rt), [previous.len(); 2]);
    press_text(rt, "!");
}

/// Advance Rune's monotonic window clock, not the fleet model's clock.
fn pass(rt: &mut Runtime<App>, seconds: f64) {
    for _ in 0..(seconds * 100.).round() as usize {
        rt.frame(0.01);
    }
}

#[test]
fn chat_room_and_ask_text_use_saved_keys_and_reopen_in_their_boxes() {
    let folder = Config::new();
    let mut rt = folder.window(false);
    let agent = agents(&rt).remove(0);
    show_chat(&mut rt, &agent);
    type_words(&mut rt, &chat_box(), "A note for this Fonso");
    let room = show_room(&mut rt);
    type_words(&mut rt, &room_box(room), "A post for this room");
    let ask = show_ask(&mut rt);
    type_words(&mut rt, ANSWER, "I need more time to decide");
    assert!(!folder.file().exists());
    pass(&mut rt, 0.55);
    assert_eq!(
        folder.contents(),
        json!({
            (agent.clone()): "A note for this Fonso",
            ROOM: "A post for this room",
            (ask_key(&ask, "answer")): "I need more time to decide",
        })
    );
    drop(rt);

    let mut rt = folder.window(false);
    show_chat(&mut rt, &agent);
    append_at_end(&mut rt, &chat_box(), "A note for this Fonso");
    let room = show_room(&mut rt);
    append_at_end(&mut rt, &room_box(room), "A post for this room");
    assert_eq!(show_ask(&mut rt), ask);
    append_at_end(&mut rt, ANSWER, "I need more time to decide");
    pass(&mut rt, 0.55);
    assert_eq!(
        folder.contents(),
        json!({
            (agent): "A note for this Fonso!",
            ROOM: "A post for this room!",
            (ask_key(&ask, "answer")): "I need more time to decide!",
        })
    );
}

/// Sending takes the words out of the box's draft; the message keeps them
/// in the file, under its own entry, until Occipital takes it.
#[test]
fn a_sent_chat_messages_draft_is_forgotten_and_its_words_kept_with_the_message() {
    let folder = Config::new();
    let mut rt = folder.window(false);
    let agent = agents(&rt).remove(0);
    show_chat(&mut rt, &agent);
    type_words(&mut rt, &chat_box(), "Ready for review");
    pass(&mut rt, 0.55);
    assert_eq!(folder.contents()[&agent], "Ready for review");
    rt.update(|s, _| *s.windows.first_mut().gate = Gate::settled(crate::gate::now(s)));
    super::physical_return(&mut rt);
    assert_eq!(
        rt.state.data.outbox.sent.len(),
        1,
        "the offline send path ran"
    );
    pass(&mut rt, 0.55);
    let saved = folder.contents();
    assert!(
        saved.get(&agent).is_none(),
        "the sent text was saved again as a draft"
    );
    assert_eq!(
        saved[sent_entry(&agent)]["sent"][0]["text"],
        "Ready for review"
    );
}

#[test]
fn a_closed_ask_keeps_the_unsent_reply_until_discard_even_across_restarts() {
    use crate::dialog::one_holder::By;
    use crate::panes::{ask_dialog, document::outside};
    let folder = Config::new();
    let mut rt = folder.window(false);
    let id = show_ask(&mut rt);
    let ask = rt
        .state
        .model
        .asks
        .iter()
        .find(|ask| ask.id == id)
        .unwrap()
        .clone();
    let question = "Can the Fonso start this without an account?";
    type_words(&mut rt, QUESTION, question);
    let key = ask_key(&id, "question");
    assert_eq!(rt.state.drafts.get(&key).unwrap().text, question);
    // The Alfonso ends the ask before the editor's next scheduled save.
    rt.update(|s, _| s.model.asks.retain(|ask| ask.id != id));
    pass(&mut rt, 0.6);
    assert_eq!(
        folder.contents()[&key],
        question,
        "closing the ask erased the reply"
    );
    assert!(
        rect_of(&rt, QUESTION).is_some(),
        "the box left with the question"
    );
    drop(rt);

    let reopen = |rt: &mut Runtime<App>| {
        rt.update(|s, _| {
            s.model.asks.retain(|ask| ask.id != id);
            let row = alfonso_core::model::ClosedAsk {
                id: id.clone(),
                question: ask.q.clone(),
                outcome: "dismissed".into(),
                answer: None,
                closed_at: s.model.now,
            };
            ask_dialog::open_closed(s, By::Itself(s.windows.first_id()), &ask.agent, &row).unwrap();
        });
        settle(rt, 3);
    };
    let mut rt = folder.window(false);
    reopen(&mut rt);
    let holds = |rt: &Runtime<App>| rt.state.drafts.get(&key).map(|draft| draft.text.clone());
    assert_eq!(
        holds(&rt).as_deref(),
        Some(question),
        "lost the draft on restart"
    );
    assert!(rect_of(&rt, QUESTION).is_some());
    outside::start_recording_copies();
    focus(&mut rt, "ask-copy-draft");
    press_return(&mut rt, false);
    settle(&mut rt, 2);
    assert_eq!(outside::finish_recording_copies(), [question]);
    assert_eq!(folder.contents()[&key], question, "copy consumed the draft");
    let discard = rect_of(&rt, "ask-discard-draft").unwrap();
    super::click(&mut rt, discard);
    settle(&mut rt, 2);
    assert_eq!(
        holds(&rt).as_deref(),
        Some(question),
        "discard needs confirmation"
    );
    let confirm = rect_of(&rt, "ask-discard-draft-confirm").unwrap();
    super::click(&mut rt, confirm);
    pass(&mut rt, 0.6);
    assert!(rect_of(&rt, QUESTION).is_none());
    assert!(folder.contents().get(&key).is_none());
    drop(rt);
    let mut rt = folder.window(false);
    reopen(&mut rt);
    assert!(rect_of(&rt, "ask-copy-draft").is_none());
}

#[test]
fn an_answered_ask_loses_all_its_fields_at_the_next_save() {
    let folder = Config::new();
    let mut rt = folder.window(false);
    let ask = show_ask(&mut rt);
    type_words(&mut rt, QUESTION, "Can you clarify the deadline?");
    type_words(&mut rt, ANSWER, "Yes, I can review that.");
    pass(&mut rt, 0.55);
    assert_eq!(folder.contents().as_object().unwrap().len(), 2);
    rt.update(|s, _| *s.windows.first_mut().gate = Gate::settled(crate::gate::now(s)));
    super::physical_return(&mut rt);
    assert!(
        rt.state.windows.first().dialog.is_none(),
        "the sample accepted the answer"
    );
    assert!(rt.state.drafts.get(&ask_key(&ask, "question")).is_none());
    pass(&mut rt, 0.55);
    assert_eq!(folder.contents(), json!({}));
}

#[test]
fn clearing_a_room_box_removes_its_entry_at_the_next_save() {
    let folder = Config::new();
    let mut rt = folder.window(false);
    let room = show_room(&mut rt);
    type_words(&mut rt, &room_box(room), "X");
    pass(&mut rt, 0.55);
    assert_eq!(folder.contents()[ROOM], "X");
    press_key(&mut rt, Key::Backspace);
    pass(&mut rt, 0.55);
    assert_eq!(folder.contents(), json!({}));
}

#[test]
fn chat_drafts_stay_separate_when_switching_alfonsos_and_remounting_the_pane() {
    let folder = Config::new();
    let mut rt = folder.window(false);
    let ids = agents(&rt);
    let (first, second) = (&ids[0], &ids[1]);
    show_chat(&mut rt, first);
    type_words(&mut rt, &chat_box(), "For the first");
    show_chat(&mut rt, second);
    focus(&mut rt, &chat_box());
    assert_eq!(caret(&rt), [0, 0]);
    press_text(&mut rt, "For the second");
    show_room(&mut rt);
    assert!(rect_of(&rt, &chat_box()).is_none());
    show_chat(&mut rt, first);
    append_at_end(&mut rt, &chat_box(), "For the first");
    show_chat(&mut rt, second);
    append_at_end(&mut rt, &chat_box(), "For the second");
    pass(&mut rt, 0.55);
    assert_eq!(
        folder.contents(),
        json!({ (first): "For the first!", (second): "For the second!" })
    );
}

#[test]
fn a_room_draft_reopens_with_its_quote_and_both_fields() {
    let folder = Config::new();
    let mut rt = folder.window(false);
    let pane = show_room(&mut rt);
    type_words(&mut rt, &room_box(pane), "Here is the update:");
    focus(&mut rt, &crate::holder::pane_key(pane));
    press_text(&mut rt, "q");
    type_words(&mut rt, &room_box(pane), "Can we continue?");
    pass(&mut rt, 0.55);
    let quoted = json!({
        "text": "Can we continue?",
        "quotes": [{"before": "Here is the update:", "quote": "Ordinary progress update."}],
    });
    assert_eq!(folder.contents()[ROOM], quoted);
    drop(rt);

    let mut rt = folder.window(false);
    let pane = show_room(&mut rt);
    assert!(rect_of(&rt, "room-quote-0").is_some());
    assert!(top_of(&rt, "Ordinary progress update.").is_some());
    append_at_end(
        &mut rt,
        &format!("room-before-{pane}-0"),
        "Here is the update:",
    );
    append_at_end(&mut rt, &room_box(pane), "Can we continue?");
    pass(&mut rt, 0.55);
    assert_eq!(
        folder.contents()[ROOM],
        json!({
            "text": "Can we continue?!",
            "quotes": [{"before": "Here is the update:!", "quote": "Ordinary progress update."}],
        })
    );
}

#[test]
fn a_chat_draft_reopens_with_both_fields_and_its_quote_but_a_script_writes_none() {
    let folder = Config::new();
    let mut rt = folder.window(false);
    let agent = agents(&rt).remove(0);
    let words = crate::chat::composer::words_key(2, &agent);
    show_chat(&mut rt, &agent);
    rt.update(|s, _| super::chat_quotes::put_page(s, &agent));
    settle(&mut rt, 2);
    type_words(&mut rt, &words, "Earlier words");
    focus(&mut rt, &crate::holder::pane_key(2));
    press_text(&mut rt, "q");
    press_text(&mut rt, "My comment");
    assert!(!folder.file().exists());
    pass(&mut rt, 0.55);
    let expected = json!({ (agent.clone()): {
        "text": "My comment",
        "quotes": [{"before": "Earlier words", "quote": "Build passed. 1,651 tests"}],
    }});
    assert_eq!(folder.contents(), expected);
    drop(rt);

    let mut rt = folder.window(false);
    show_chat(&mut rt, &agent);
    assert!(rect_of(&rt, "chat-quote-0").is_some());
    append_at_end(&mut rt, "chat-before-2-0", "Earlier words");
    append_at_end(&mut rt, &words, "My comment");

    let scripted = Config::new();
    let mut rt = scripted.window(true);
    show_chat(&mut rt, &agent);
    rt.update(|s, _| super::chat_quotes::put_page(s, &agent));
    settle(&mut rt, 2);
    focus(&mut rt, &crate::holder::pane_key(2));
    press_text(&mut rt, "q");
    press_text(&mut rt, "The script typed this");
    assert!(rect_of(&rt, "chat-quote-0").is_some());
    pass(&mut rt, 0.55);
    assert!(!scripted.file().exists());
}

#[test]
fn q_does_not_quote_into_a_chat_opened_from_a_recording() {
    let folder = Config::new();
    let recording = folder.dir.join("recording");
    std::fs::create_dir(&recording).unwrap();
    std::fs::write(
        recording.join("page.json"),
        include_bytes!("../../fixtures/phone-reader-say-v3/01-newest-page.json"),
    )
    .unwrap();
    let mut rt = folder.open(false, Some(recording.to_str().unwrap().into()));
    let agent = agents(&rt).remove(0);
    show_chat(&mut rt, &agent);
    focus(&mut rt, &crate::holder::pane_key(2));
    press_text(&mut rt, "q");
    assert_eq!(super::keyboard_at(&rt), Some(crate::holder::pane_key(2)));
    assert!(rt.state.composer(&agent).unwrap().draft.quotes.is_empty());
    assert!(rect_of(&rt, "chat-quote-0").is_none());
}

#[test]
fn typing_writes_once_per_pause_and_leaves_no_draft_wake_pending() {
    let folder = Config::new();
    let mut rt = folder.window(false);
    super::quiet_motion(&mut rt);
    let agent = agents(&rt).remove(0);
    show_chat(&mut rt, &agent);
    focus(&mut rt, &chat_box());
    press_text(&mut rt, "a");
    for character in ["b", "c", "d", "e"] {
        pass(&mut rt, 0.2);
        assert_eq!(rt.state.drafts.writes, 0, "typing was not over");
        press_text(&mut rt, character);
    }
    pass(&mut rt, 0.45);
    assert_eq!(rt.state.drafts.writes, 0);
    pass(&mut rt, 0.1);
    assert_eq!(rt.state.drafts.writes, 1);
    assert_eq!(folder.contents()[&agent], "abcde");
    assert_eq!(
        rt.wake_deadline(),
        None,
        "a sample window needs no other timer"
    );
    press_text(&mut rt, "!");
    pass(&mut rt, 0.55);
    assert_eq!(rt.state.drafts.writes, 2);
    assert_eq!(folder.contents()[&agent], "abcde!");
}

#[test]
fn closing_or_quitting_saves_pending_drafts_once_unless_a_script_is_driving() {
    for scripted in [false, true] {
        let folder = Config::new();
        let mut rt = folder.window(scripted);
        let agent = agents(&rt).remove(0);
        show_chat(&mut rt, &agent);
        type_words(&mut rt, &chat_box(), "The last words");
        if scripted {
            // A window that a script drives (a picture run) writes nothing,
            // so a draft already pending in memory must not be saved either.
            rt.update(|s, _| s.drafts.set_text(&agent, "Not a persisting draft".into()));
        } else {
            assert!(
                rt.wake_deadline().is_some(),
                "the save timer is still pending"
            );
        }
        assert!(
            !folder.file().exists(),
            "nothing has been saved before shutdown"
        );
        rt.update(crate::placement::close_or_quit);
        rt.update(crate::placement::close_or_quit);
        if scripted {
            assert!(!folder.file().exists());
        } else {
            assert!(
                folder.file().exists(),
                "the close hook did not flush the pending draft"
            );
            assert_eq!(folder.contents()[&agent], "The last words");
            assert_eq!(
                rt.state.drafts.writes, 1,
                "close and quit each wrote the same draft"
            );
        }
    }
}

/// The process ends right after a quit, and with it the threads that write,
/// so the quit waits for a disk that is slow just then.
#[test]
fn a_quit_waits_for_the_last_words_on_a_slow_disk() {
    let folder = Config::new();
    let mut rt = folder.window(false);
    let saves = crate::snapshot_writer::Saves::apart();
    let file = folder.file();
    rt.update(move |s, tx| {
        s.saves = saves.clone();
        s.drafts.saves = saves.clone();
        saves.queue(&file, || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            Ok(())
        });
        s.drafts.set_text("agent_a", "The last words".into());
        crate::placement::quit(s, tx);
    });
    assert_eq!(folder.contents()["agent_a"], "The last words");
}

#[test]
fn an_unreadable_file_is_logged_and_not_overwritten_by_an_empty_store() {
    let folder = Config::new();
    let broken = r#"{"agent_a":"A partial draft", "broken": "#;
    std::fs::write(folder.file(), broken).unwrap();
    let mut rt = folder.window(false);
    let error = rt
        .state
        .drafts
        .read_error
        .as_deref()
        .expect("the unreadable file was logged");
    assert!(error.contains("drafts.json could not be read"));
    assert!(error.contains("no drafts kept"));
    assert!(rt.state.drafts.get("agent_a").is_none());
    assert!(rt.state.drafts.get("product_only").is_none());
    pass(&mut rt, 0.55);
    assert_eq!(std::fs::read_to_string(folder.file()).unwrap(), broken);
    assert_eq!(rt.state.drafts.writes, 0);
    let agent = agents(&rt).remove(0);
    show_chat(&mut rt, &agent);
    type_words(&mut rt, &chat_box(), "A new draft");
    pass(&mut rt, 0.55);
    assert_eq!(folder.contents(), json!({ (agent): "A new draft" }));
}

#[test]
fn document_notes_are_left_untouched_when_the_next_draft_is_saved() {
    use alfonso_core::wire::{
        notes::Notes,
        reviews::{Kind, Subject},
    };
    let folder = Config::new();
    let mut notes = Notes::new(Subject::File {
        path: "/p/plan.md".into(),
        sha256: "a".repeat(64),
        agent: "agent_a".into(),
    });
    let id = notes.add(Kind::Comment, None);
    notes.edit(&id, Some("Keep this note too.".into()), None);
    notes.round_to_send(None, "send-1").unwrap();
    let saved = json!({ "notes/file:/p/plan.md": notes });
    folder.seed(saved.clone());
    let mut rt = folder.window(false);
    let agent = agents(&rt).remove(0);
    show_chat(&mut rt, &agent);
    type_words(&mut rt, &chat_box(), "One more thought");
    pass(&mut rt, 0.55);
    let written = folder.contents();
    // Kept by path alone, as an earlier version did, they now belong to the
    // Fonso they name.
    assert_eq!(
        written["notes/file/here/agent_a//p/plan.md"],
        saved["notes/file:/p/plan.md"]
    );
    assert!(written.get("notes/file:/p/plan.md").is_none());
    assert_eq!(written[&agent], "One more thought");
}

#[test]
fn a_script_driven_window_writes_no_drafts_file() {
    let folder = Config::new();
    let mut rt = folder.window(true);
    let agent = agents(&rt).remove(0);
    show_chat(&mut rt, &agent);
    type_words(&mut rt, &chat_box(), "The script really typed this");
    assert_eq!(
        rt.state.drafts.get(&agent).unwrap().text,
        "The script really typed this"
    );
    pass(&mut rt, 0.55);
    assert!(!folder.file().exists(), "a script wrote the drafts file");
}

#[test]
fn dropping_the_headless_runtime_does_not_run_native_close_hooks() {
    let folder = Config::new();
    let mut rt = folder.window(false);
    let agent = agents(&rt).remove(0);
    show_chat(&mut rt, &agent);
    type_words(&mut rt, &chat_box(), "Too soon to save");
    drop(rt);
    assert!(!folder.file().exists());
}

/// The drafts file's entry for the room's posts the module hasn't taken.
const POSTS: &str = "posts/rm_verified_words";

/// Answers the room's posts with `reply`, through a settled gate, and
/// notes what the drafts file held as each request left.
fn answer_posts(
    rt: &mut Runtime<App>,
    file: PathBuf,
    reply: fn() -> Result<Vec<u8>, subc_client_rs::CallError>,
) -> Rc<RefCell<Vec<Value>>> {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let noted = seen.clone();
    rt.update(move |s, _| {
        s.room_calls = Some(crate::panes::room_posts::Calls {
            sent: Vec::new(),
            post_authorizations: Vec::new(),
            reply: Box::new(move |_| {
                let held = std::fs::read(&file)
                    .ok()
                    .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                    .unwrap_or(Value::Null);
                noted.borrow_mut().push(held);
                reply()
            }),
        });
        *s.windows.first_mut().gate = Gate::settled(crate::gate::now(s));
    });
    seen
}

fn lost() -> Result<Vec<u8>, subc_client_rs::CallError> {
    Err(subc_client_rs::CallError::OutcomeUnknown(
        "lost reply".into(),
    ))
}

fn never_sent() -> Result<Vec<u8>, subc_client_rs::CallError> {
    Err(subc_client_rs::CallError::from(
        subc_protocol::FrameBuildError::BodyExceedsMax {
            body_len: 2,
            max: 1,
        },
    ))
}

fn taken() -> Result<Vec<u8>, subc_client_rs::CallError> {
    Ok(
        json!({"result": {"roomId": ROOM, "eventId": "event-1", "state": "committed"}})
            .to_string()
            .into_bytes(),
    )
}

/// The post is on disk before its request leaves, stays there, waiting,
/// while its answer is lost, and after a restart is back among the room's
/// posts, waiting to go again under the same request.
#[test]
fn a_room_post_is_on_disk_before_it_leaves_and_comes_back_after_a_restart() {
    let folder = Config::new();
    let mut rt = folder.window(false);
    let pane = show_room(&mut rt);
    let seen = answer_posts(&mut rt, folder.file(), lost);
    type_words(&mut rt, &room_box(pane), "Kept before it left");
    super::physical_return(&mut rt);
    settle(&mut rt, 2);
    let at_send = seen.borrow()[0].clone();
    let kept = at_send[POSTS]["posts"][0].clone();
    assert_eq!(kept["params"]["text"], "Kept before it left");
    assert_eq!(kept["state"], "sending", "not on disk before it left");
    let after = folder.contents()[POSTS]["posts"][0].clone();
    assert_eq!(after["state"], "waiting");
    assert_eq!(after["params"], kept["params"]);
    drop(rt);

    let mut rt = folder.window(false);
    show_room(&mut rt);
    let pending = rt.state.data.room_writes.pending(ROOM);
    assert_eq!(pending.len(), 1, "the post didn't come back");
    assert_eq!(pending[0].params, kept["params"]);
    assert!(pending[0].may_retry());
    assert!(top_of(&rt, "Kept before it left").is_some());
    assert!(top_of(&rt, unsent::MAY_NOT_HAVE_ARRIVED).is_none());
}

/// A post waiting for its module is kept as waiting; after a restart it
/// goes again by itself under the same request, and once the module takes
/// it, it leaves the file.
#[test]
fn a_waiting_room_post_goes_again_after_a_restart_and_leaves_the_file_once_taken() {
    let folder = Config::new();
    let mut rt = folder.window(false);
    let pane = show_room(&mut rt);
    answer_posts(&mut rt, folder.file(), never_sent);
    type_words(&mut rt, &room_box(pane), "Waits for Prefrontal");
    super::physical_return(&mut rt);
    settle(&mut rt, 2);
    let kept = folder.contents()[POSTS]["posts"][0].clone();
    assert_eq!(kept["state"], "waiting");
    drop(rt);

    let mut rt = folder.window(false);
    answer_posts(&mut rt, folder.file(), taken);
    show_room(&mut rt);
    for _ in 0..6 {
        rt.frame(1.);
    }
    let calls = rt.state.room_calls.as_ref().unwrap();
    assert_eq!(calls.sent.len(), 1, "the waiting post didn't go again");
    let body: Value = serde_json::from_slice(&calls.sent[0].1).unwrap();
    assert_eq!(
        body["params"], kept["params"],
        "it went under a new request"
    );
    assert!(
        folder.contents().get(POSTS).is_none(),
        "the taken post stayed in the file"
    );
}

/// A post the app was sending when it closed comes back waiting, and goes
/// again by itself under its first request: Prefrontal keys a post by its
/// sendId and never posts it twice. Nothing says it may have arrived.
#[test]
fn a_room_post_cut_off_on_its_way_goes_again_by_itself_under_its_request() {
    use alfonso_core::wire::{outbox::SendState, rooms::post_params};
    let folder = Config::new();
    let params = post_params(ROOM, "Cut off", "send-cut", 1_000, false);
    folder.seed(json!({ POSTS: {"posts": [{"params": params.clone(), "state": "sending"}]} }));
    let mut rt = folder.window(false);
    answer_posts(&mut rt, folder.file(), taken);
    show_room(&mut rt);
    let pending = rt.state.data.room_writes.pending(ROOM);
    assert_eq!(pending.len(), 1);
    assert_eq!(
        pending[0].state,
        SendState::TryLater(unsent::CLOSED_WHILE_SENDING.into()),
        "one cut off on its way doesn't wait"
    );
    assert!(top_of(&rt, unsent::MAY_NOT_HAVE_ARRIVED).is_none());
    for _ in 0..6 {
        rt.frame(1.);
    }
    let calls = rt.state.room_calls.as_ref().unwrap();
    assert_eq!(calls.sent.len(), 1, "the cut-off post didn't go again");
    let body: Value = serde_json::from_slice(&calls.sent[0].1).unwrap();
    assert_eq!(body["params"], params, "it went under a new request");
}

/// The drafts file's entry for `agent`'s messages Occipital hasn't taken.
fn sent_entry(agent: &str) -> String {
    alfonso_core::drafts::sent_key(agent)
}

/// Makes `agent`'s chat one the app can send to, a session Occipital
/// serves, with every send recorded instead of going out, and lets a press
/// through the input gate.
fn record_chat_sends(rt: &mut Runtime<App>, agent: &str) {
    let agent = agent.to_string();
    rt.update(move |s, _| {
        let row = serde_json::from_value(json!({
            "agentId": agent, "activity": "idle",
            "residence": { "harness": "broca", "session": "ses_kept", "state": "active" }
        }))
        .unwrap();
        s.data.residences.rows.insert(agent.clone(), row);
        let key = ("broca".to_string(), "ses_kept".to_string());
        s.data.hold_chat_page(&key, &json!({"messages": []}));
        s.chat_sends = Some(Vec::new());
        *s.windows.first_mut().gate = Gate::settled(crate::gate::now(s));
    });
    settle(rt, 2);
}

/// Sends `words` from `agent`'s message box and returns the send that left.
fn send_chat(rt: &mut Runtime<App>, agent: &str, words: &str) -> outbox::Sent {
    show_chat(rt, agent);
    record_chat_sends(rt, agent);
    type_words(rt, &chat_box(), words);
    super::physical_return(rt);
    settle(rt, 2);
    let sends = rt.state.chat_sends.as_ref().unwrap();
    assert_eq!(sends.len(), 1, "the message didn't leave");
    sends[0].clone()
}

/// Occipital's answer to `sent` landing as `result`, read as a real one is.
fn answer_chat(
    rt: &mut Runtime<App>,
    sent: &outbox::Sent,
    result: Result<Vec<u8>, subc_client_rs::CallError>,
) {
    let delivery = sent.recorded_delivery(result);
    let id = sent.id.clone();
    rt.update(move |s, _| s.data.outbox.apply_delivery(&id, delivery));
    settle(rt, 2);
}

fn chat_taken() -> Result<Vec<u8>, subc_client_rs::CallError> {
    Ok(json!({"result": {"ok": true}}).to_string().into_bytes())
}

fn chat_refused() -> Result<Vec<u8>, subc_client_rs::CallError> {
    Err(subc_client_rs::CallError::Module(
        subc_protocol::ErrorBody::new("task_paused", "paused"),
    ))
}

/// The message is on disk, in place of the box's words, before its
/// request leaves, and after a restart it is back in its chat, with its
/// words, as one that may have arrived, under the same id.
#[test]
fn a_chat_message_is_on_disk_before_it_leaves_and_comes_back_after_a_restart() {
    let folder = Config::new();
    let mut rt = folder.window(false);
    let agent = agents(&rt).remove(0);
    let sent = send_chat(&mut rt, &agent, "Kept before it left");
    let at_send = rt.state.chat_sends_on_disk[0].clone();
    let kept = at_send[sent_entry(&agent)]["sent"][0].clone();
    assert_eq!(kept["text"], "Kept before it left");
    assert_eq!(kept["state"], "sending", "not on disk before it left");
    assert_eq!(kept["id"], sent.id.as_str());
    assert!(
        at_send.get(&agent).is_none(),
        "the sent words stayed in the file as a draft"
    );
    drop(rt);

    let mut rt = folder.window(false);
    show_chat(&mut rt, &agent);
    let back: Vec<_> = rt.state.data.outbox.for_agent(&agent).cloned().collect();
    assert_eq!(back.len(), 1, "the message didn't come back");
    assert_eq!(back[0].id, sent.id);
    assert_eq!(
        back[0].state,
        outbox::SendState::Unknown(unsent::CLOSED_WHILE_SENDING.into())
    );
    assert!(
        top_of(&rt, "Kept before it left").is_some(),
        "its words aren't in the chat"
    );
    assert!(top_of(&rt, unsent::MAY_NOT_HAVE_ARRIVED).is_some());
}

/// A refusal can arrive before the first visit to this chat. Its files
/// must stay on disk while no message box can take them back.
#[test]
fn delivery_proof_refused_files_survive_a_restart_before_the_first_visit() {
    let folder = Config::new();
    let mut rt = folder.window(false);
    let agent = "not-yet-open";
    let picture = [9_u8, 8, 7, 6];
    let mut sent = outbox::Sent::for_test(
        "Read these",
        outbox::SendState::TooManyFiles("Remove a file".into()),
    );
    sent.agent = agent.into();
    sent.files = vec![alfonso_core::attachments::Staged {
        name: "picture.png".into(),
        mime: "image/png".into(),
        bytes: std::sync::Arc::from(picture),
    }];
    rt.update(move |s, _| {
        s.data.outbox.sent.push(sent);
        s.keep_chat_sent();
    });
    settle(&mut rt, 3);
    assert_eq!(
        folder.contents()[sent_entry(agent)]["sent"][0]["text"],
        "Read these"
    );
    drop(rt);
    let mut rt = folder.window(false);
    record_chat_sends(&mut rt, agent);
    let saved = rt.state.data.outbox.for_agent(agent).next().unwrap();
    assert!(matches!(saved.state, outbox::SendState::TooManyFiles(_)));
    assert_eq!(saved.files[0].bytes.as_ref(), &picture);
    rt.update(|s, _| {
        let mut row = s.model.agents[0].clone();
        row.id = agent.into();
        row.name = "Linden".into();
        s.model.agents.push(row);
    });
    show_chat(&mut rt, agent);
    settle(&mut rt, 3);
    let editor = rt.state.composer(agent).unwrap();
    assert_eq!(editor.draft.text, "Read these");
    assert_eq!(editor.files.staged.len(), 1);
    assert_eq!(editor.files.staged[0].bytes.as_ref(), &picture);
    assert!(rt.state.chat_sends.as_ref().unwrap().is_empty());
    assert!(folder.contents().get(sent_entry(agent)).is_none());
}

/// A message that couldn't reach Occipital waits in its chat and in the
/// file, goes again by itself under the same id, and leaves the file once
/// Occipital takes it.
#[test]
fn a_chat_message_that_cant_reach_occipital_goes_again_under_its_id_until_taken() {
    let folder = Config::new();
    let mut rt = folder.window(false);
    let agent = agents(&rt).remove(0);
    let sent = send_chat(&mut rt, &agent, "Waits for Occipital");
    answer_chat(&mut rt, &sent, never_sent());
    let kept = folder.contents()[sent_entry(&agent)]["sent"][0].clone();
    assert!(kept["state"]["try_later"].is_string(), "{kept}");
    assert_eq!(kept["waits"], true, "it doesn't wait in the file");
    for _ in 0..6 {
        rt.frame(1.);
    }
    let sends = rt.state.chat_sends.as_ref().unwrap();
    assert_eq!(sends.len(), 2, "the waiting message didn't go again");
    assert_eq!(sends[1].id, sent.id, "it went again under a new id");
    assert!(
        top_of(&rt, "Can\u{2019}t reach Chat Views").is_some(),
        "its line doesn't say it waits"
    );
    let again = sends[1].clone();
    answer_chat(&mut rt, &again, chat_taken());
    assert_eq!(
        rt.state.data.outbox.get(&sent.id).map(|sent| sent.state),
        Some(outbox::SendState::Taken)
    );
    // Its words stay in the file until the chat has it, for a refusal that comes
    // after a restart.
    assert!(folder.contents().get(sent_entry(&agent)).is_some());
    let row = json!({"messageId": "m1", "ordinal": 1, "role": "user", "clientMessageId": sent.id,
        "parts": [{"type": "text", "text": "Waits for Occipital"}]});
    rt.update(|s, _| {
        let chat = s.data.chat_of(&agent).unwrap();
        let page = crate::chat::served::page(&[row]);
        crate::chat::scenes::hold_page(s, &chat, &page);
    });
    settle(&mut rt, 3);
    assert!(rt.state.data.outbox.get(&sent.id).is_none());
    assert!(
        folder.contents().get(sent_entry(&agent)).is_none(),
        "the message that the chat has stayed in the file"
    );
    assert!(top_of(&rt, "Waits for Occipital").is_some());
}

/// A message refused for a reason waiting won't change stays in its chat
/// and in the file, says it couldn't be sent, and never goes again.
#[test]
fn a_refused_chat_message_stays_and_never_goes_again() {
    let folder = Config::new();
    let mut rt = folder.window(false);
    let agent = agents(&rt).remove(0);
    let sent = send_chat(&mut rt, &agent, "Refused words");
    answer_chat(&mut rt, &sent, chat_refused());
    for _ in 0..40 {
        rt.frame(1.);
    }
    assert_eq!(
        rt.state.chat_sends.as_ref().unwrap().len(),
        1,
        "the refused message went again"
    );
    let kept = folder.contents()[sent_entry(&agent)]["sent"][0].clone();
    assert_eq!(kept["text"], "Refused words");
    assert!(kept["state"]["not_sent"].is_string(), "{kept}");
    assert!(top_of(&rt, unsent::COULDNT_BE_SENT).is_some());
    assert!(top_of(&rt, "This Fonso is paused.").is_some());
}

/// A window a script drives neither sends a waiting message again nor
/// writes the file, though it shows the message.
#[test]
fn a_script_driven_window_sends_no_waiting_chat_message_and_saves_nothing() {
    let folder = Config::new();
    let mut rt = folder.window(false);
    let agent = agents(&rt).remove(0);
    let sent = send_chat(&mut rt, &agent, "Waits for Occipital");
    answer_chat(&mut rt, &sent, never_sent());
    drop(rt);
    let before = std::fs::read(folder.file()).unwrap();

    let mut rt = folder.window(true);
    show_chat(&mut rt, &agent);
    rt.update(|s, _| s.chat_sends = Some(Vec::new()));
    for _ in 0..10 {
        rt.frame(1.);
    }
    assert!(
        rt.state.chat_sends.as_ref().unwrap().is_empty(),
        "a scripted window sent a message again"
    );
    assert!(top_of(&rt, "Waits for Occipital").is_some());
    drop(rt);
    assert_eq!(std::fs::read(folder.file()).unwrap(), before);
}
