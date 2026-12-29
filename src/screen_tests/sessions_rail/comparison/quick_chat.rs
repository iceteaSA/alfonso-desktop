//! A quick session as its window draws it, in the ordinary Chat pane, and
//! what that pane does with it: its answers whole, one Working line, the
//! four levels in its header. Pictures of it are written by hand, on a
//! computer with a graphics device:
//!
//! `SESSIONS_CAPTURE=<folder> cargo test --bin alfonso-desktop -- \
//!  --ignored capture_quick_chat`
//!
//! writes `<folder>/<state>-<width>.png` at 980, 1280 and 1728 points wide
//! for the states `plain` (a session's chat where this computer can't take
//! dictation), `thread` (the same where it can), `identity` (with the keyboard
//! on its pane, which says its whole name), `detail` (its detail panel
//! open), `remote` (a session on another computer), `busy` (a reply running,
//! with Stop), `away` (its computer out of reach, with a kept draft),
//! `last-known` (its row no longer proved) and `unavailable` (a session
//! nothing was ever verified of), and `narrow.png`, a session of a long name
//! in the narrowest pane a Chat has.
//!
//! What the chat says is sample data made up for these tests: its title, computers,
//! folders, persona and messages, served by the computers' recording stand-ins as a
//! chat read answers, never recorded data.

use serde_json::{Value, json};

use super::quick_personas::SIZES;
use super::*;
use crate::chat::quick::ALERT;
use crate::screen_tests::sessions_rail::chat::{
    connected, rows as rows_key, sheet, shown, type_words, until_drawn,
};
use crate::source::quick_sessions::chats::stop::STOP;
use crate::source::quick_sessions::recorders::{Archive, Recorder};
use alfonso_core::panes::quick_sessions::STARTERS;
use alfonso_core::wire::quick_chat::QuickChatKey;

/// The sample session's title.
pub(super) const TITLE: &str = "Why did the Windows check fail?";
const LOCAL: &str = "~/Work/Projects/bakery-orders";
const ELSEWHERE: &str = "D:\\Work\\Projects\\bakery-orders";
const MODEL: &str = "Claude Opus 4.7";
/// The reply the sample chat ends with when no reply runs.
const LAST_REPLY: &str = "Yes. Only the comparison failed.";

/// A message of the sample chat: `id`, `role`, written at `at`, its words and any
/// calls it made. An answer carries `replyMethod: "text"`, as the runners mark an
/// ordinary answer: its words are the reply to the person, not notes on the work.
fn message(id: &str, ordinal: u64, role: &str, at: i64, text: &str, tools: &[Value]) -> Value {
    let mut parts: Vec<Value> = tools.to_vec();
    if !text.is_empty() {
        parts.push(json!({"order": parts.len(), "partIndex": parts.len(),
            "partKey": parts.len().to_string(), "text": text, "type": "text"}));
    }
    let mut message = json!({"blockSummaries": [], "createdAtMs": at, "completedAtMs": at + 38,
        "messageId": id, "network": "unknown", "ordinal": ordinal, "parts": parts,
        "role": role, "text": text});
    if role == "assistant" {
        message["replyMethod"] = json!("text");
    }
    message
}

/// A call to read `file`, as the sample chat has one.
fn read_call(file: &str, status: &str) -> Value {
    json!({"arguments": json!({"filePath": file}).to_string(), "argumentsTruncated": false,
        "callId": format!("call-{file}"), "outputBytes": 100, "order": 0, "partIndex": 0,
        "partKey": "tool-0", "status": status, "tool": "read", "type": "tool"})
}

/// The key the sample's running call goes by in its chat.
const RUNNING_CALL: &str = "design:4:0";
/// A call that no row of the page shows yet.
const OTHER_CALL: &str = "design:9:0";

/// The sample's running call, started at `at`: the test being checked. As in a
/// recorded page while a call runs, its step is stored, the call has no result yet,
/// and the page names it as running ([`sample_page`]).
fn checking_call(at: i64) -> Value {
    json!({"arguments": json!({"command": "cargo test path_components",
            "description": "Checking the test"}).to_string(),
        "argumentsTruncated": false, "callId": "call-checking", "callKey": RUNNING_CALL,
        "partIndex": 0, "partKey": "tool-0", "startedAtMs": at, "tool": "bash",
        "type": "tool"})
}

/// The sample chat as a chat read gives it, built on the shape of the recorded
/// page: settled, or with the reply to the person's second message under way, its
/// call running.
pub(super) fn sample_page(now: i64, busy: bool) -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures/phone-reader-quick-session-v1/model-runner-01-page.json");
    let mut page: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let at = now - 3 * 60_000;
    let mut messages = vec![
        message("design.1", 1, "user", at, TITLE, &[]),
        message(
            "design.2",
            2,
            "assistant",
            at + 2_000,
            "The test expects `docs/example.txt`. Windows returned `docs\\example.txt`. \
             Both paths point to the same file.",
            &[read_call("test-results.txt", "completed")],
        ),
    ];
    if busy {
        // The person's follow-up eight seconds ago, and the call its reply
        // runs, started a second later.
        let asked = now - 8_000;
        let started = asked + 1_000;
        messages.push(message(
            "design.3",
            3,
            "user",
            asked,
            "Compare the path components instead.",
            &[],
        ));
        messages.push(message(
            "design.4",
            4,
            "assistant",
            started,
            "",
            &[checking_call(started)],
        ));
        let result = &mut page["result"];
        result["activity"] = json!("busy");
        result["lastRun"] = json!({"runId": "run-quick", "state": "active"});
        result["running"] = json!({"callKey": RUNNING_CALL, "startedAtMs": started,
            "tool": "bash",
            "input": {"command": "cargo test path_components",
                "description": "Checking the test"}});
        // The first turn ended with its answer; the one running now hasn't.
        result["turnEnds"] = json!(["design.2"]);
    } else {
        messages.push(message(
            "design.3",
            3,
            "user",
            at + 60_000,
            "Did the file open?",
            &[],
        ));
        messages.push(message(
            "design.4",
            4,
            "assistant",
            at + 62_000,
            LAST_REPLY,
            &[],
        ));
        page["result"]["turnEnds"] = json!(["design.2", "design.4"]);
    }
    page["result"]["messages"] = Value::Array(messages);
    page
}

/// Queues the replies the sample chat is read with. Gives the time it was made at.
fn queue_design(rig: &Rig, recorder: &Recorder, busy: bool) -> i64 {
    let made_at = rig.rt.state.model.now;
    let script = &recorder.script;
    script.queue_list(&sample_page(made_at, busy));
    script.queue_reply(Archive::ChatV1, "model-runner-02-details");
    made_at
}

/// Lists a session of Studio's hosted in OpenCode, one whose model steps
/// Spending Tracker stores, as row `id` by notice `version` of its watch.
/// Every session listed so has the same id there, whatever its `harness`.
pub(super) fn list_open_code(
    rig: &mut Rig,
    recorder: &Recorder,
    (version, id): (u64, &'static str),
    harness: &str,
) {
    let mut row = session(rig, (A, "Studio"), id, Some(TITLE), LOCAL, 2);
    row["runner"] = json!("thalamus-harness");
    row["harness"] = json!(harness);
    row["session"] = json!("design-code");
    row["persona"] = json!(STARTERS[1]);
    row["model"]["model"] = json!(MODEL);
    recorder.script.add_row(row);
    recorder.notice(&json!({"version": version, "changed": [id]}));
    rig.until("the session listed", |rig| {
        rig.rows(1, A).iter().any(|listed| listed == id)
    });
}

/// Lists such a session as row `code` and shows it, with the sample chat.
pub(super) fn show_open_code(rig: &mut Rig, recorder: &Recorder) {
    list_open_code(rig, recorder, (1, "code"), "opencode2");
    queue_design(rig, recorder, false);
    click_row(&mut rig.rt, A, "code");
    until_drawn(rig, LAST_REPLY);
    rig.rt.update(|_, tx| tx.blur());
    settle(&mut rig.rt, 2);
}

/// Window of `size` showing the sample session's chat, on Workshop when `remote`,
/// else on Studio, with a reply running when `busy`; then `draw`.
pub(super) fn chat_page(
    size: (u32, u32),
    remote: bool,
    busy: bool,
    draw: impl FnOnce(&mut Rig, &QuickChatKey, &Recorder),
) {
    let mut rig = connected((size.0 as f32, size.1 as f32));
    let studio = rig.pair("fa", A);
    let workshop = rig.pair("fb", B);
    let (owner, name, folder, recorder) = if remote {
        (B, "Workshop", ELSEWHERE, &workshop)
    } else {
        (A, "Studio", LOCAL, &studio)
    };
    let mut first = session(&rig, (owner, name), "windows", Some(TITLE), folder, 3);
    first["persona"] = json!(STARTERS[1]);
    first["model"]["model"] = json!(MODEL);
    let notes = session(
        &rig,
        (A, "Studio"),
        "notes",
        Some("Check the release notes"),
        "/Users/me/Work/trail-club",
        18,
    );
    let garden = session(
        &rig,
        (B, "Workshop"),
        "garden",
        None,
        "/Users/me/garden",
        60,
    );
    let proposals = session(
        &rig,
        (A, "Studio"),
        "proposals",
        Some("Compare the two proposals"),
        "/Users/me/Work/phrasebook",
        120,
    );
    let query = session(
        &rig,
        (A, "Studio"),
        "query",
        Some("Explain this query"),
        "/Users/me/Work/bakery-orders",
        180,
    );
    // Each other session is a chat of its own, apart from the one shown.
    let (mut notes, mut garden, mut proposals, mut query) = (notes, garden, proposals, query);
    for (row, id) in [
        (&mut notes, "notes"),
        (&mut garden, "garden"),
        (&mut proposals, "proposals"),
        (&mut query, "query"),
    ] {
        row["session"] = json!(format!("design-{id}"));
    }
    let (mut on_studio, mut on_workshop) = (vec![notes, proposals, query], vec![garden]);
    if remote {
        on_workshop.insert(0, first);
    } else {
        on_studio.insert(0, first);
    }
    studio.script.set_rows(on_studio);
    workshop.script.set_rows(on_workshop);
    rig.until("both computers' sessions listed", |rig| {
        rig.rows(1, A).len() == if remote { 3 } else { 4 }
            && rig.rows(1, B).len() == if remote { 2 } else { 1 }
    });
    rig.ready_paired(owner, recorder);
    let made_at = queue_design(&rig, recorder, busy);
    click_row(&mut rig.rt, owner, "windows");
    let chat = shown(&rig).expect("the chat");
    if busy {
        until_drawn(&mut rig, "Compare the path components instead.");
        rig.until("Stop offered", |rig| element(&rig.rt, STOP).is_some());
        // The Working line counts to the moment the page was made, whatever
        // the machine's speed: the clock it goes by is set there.
        rig.rt.update(move |s, _| {
            *s.arrival_clock = made_at;
            s.sync_chat_panes(crate::state::FIRST);
        });
    } else {
        until_drawn(&mut rig, LAST_REPLY);
    }
    rig.rt.update(|_, tx| tx.blur());
    settle(&mut rig.rt, 2);
    draw(&mut rig, &chat, recorder);
}

#[test]
fn letters_after_click_in_quick_chat_go_to_the_draft() {
    use crate::screen_tests::sessions_rail::chat::{box_words, field, visit, writes};
    use crate::screen_tests::{AFTER_CLICK_WORDS, focused_editor, keyboard_at, press_key};

    for initial in ["", "Existing draft: "] {
        for words in AFTER_CLICK_WORDS {
            chat_page((1100, 900), false, false, |rig, chat, recorder| {
                if !initial.is_empty() {
                    type_words(&mut rig.rt, chat, initial);
                    press_key(&mut rig.rt, Key::Home);
                    press_key(&mut rig.rt, Key::Escape);
                }
                let tree = visit(&rig.rt).tree().clone();
                let at = rig
                    .rt
                    .elements()
                    .into_iter()
                    .find(|e| e.text.as_deref() == Some(LAST_REPLY) && !e.exiting)
                    .expect("the last reply is drawn")
                    .rect;
                let key = sheet(&rig.rt);
                click(&mut rig.rt, at);
                assert_eq!(keyboard_at(&rig.rt), Some(key));
                crate::screen_tests::type_without_a_frame(&mut rig.rt, words);
                let expected = format!("{initial}{words}");
                assert_eq!(box_words(rig, chat).as_deref(), Some(expected.as_str()));
                assert!(focused_editor(&rig.rt, &field(&rig.rt, chat)));
                assert_eq!(shown(rig).as_ref(), Some(chat));
                assert_eq!(visit(&rig.rt).tree(), &tree);
                assert!(rig.rt.state.navigated_pane(crate::state::FIRST).is_none());
                assert!(rig.rt.state.windows.first().dialog.is_none());
                assert!(writes(recorder).is_empty());
            });
        }
    }
}

/// Draws one window's pictures into a folder. All of a window's pictures go
/// through the one drawing surface held here: the window sends each letter's
/// shape to a surface only the first time it draws the letter, so a second
/// surface would show the pictures after the first with letters missing.
pub(super) struct Album {
    out: std::path::PathBuf,
    size: (u32, u32),
    pictures: crate::screen_tests::gpu::Pictures,
}

impl Album {
    pub(super) fn new(size: (u32, u32)) -> Self {
        let out = std::env::var_os("SESSIONS_CAPTURE").expect("set SESSIONS_CAPTURE");
        std::fs::create_dir_all(&out).unwrap();
        Self {
            out: out.into(),
            size,
            pictures: crate::screen_tests::gpu::Pictures::sized(size.0, size.1),
        }
    }

    /// Writes window `rt` as `<name>.png`.
    pub(super) fn add(&mut self, rt: &mut Runtime<App>, name: &str) {
        rt.pointer_leave();
        settle(rt, 6);
        let pixels = self.pictures.capture(rt);
        let file = self.out.join(format!("{name}.png"));
        rune::render::write_png(&file, self.size.0, self.size.1, &pixels).unwrap();
    }
}

/// This computer records and recognizes speech, so the message box offers
/// its microphone.
pub(super) fn dictation(rig: &mut Rig) {
    use crate::voice::Here;
    use alfonso_core::voice::engine::Recognizer;
    rig.rt.update(|s, _| {
        s.voice.here = Some(Here {
            records: true,
            recognizer: Recognizer::Ready,
        });
    });
    settle(&mut rig.rt, 2);
}

/// Studio lists a second session of the pair the shown one has, run by
/// another program, so neither row proves its chat any more.
pub(super) fn contested(rig: &mut Rig, recorder: &Recorder, owner: (&str, &str)) {
    let mut other = session(rig, owner, "rival", Some("Another program's"), LOCAL, 1);
    other["runner"] = json!("thalamus-harness");
    recorder.script.add_row(other);
    recorder.notice(&json!({"version": 1, "changed": ["rival"]}));
    rig.until("the rival listed", |rig| {
        rig.rows(1, owner.0).iter().any(|id| id == "rival")
    });
    settle(&mut rig.rt, 3);
}

#[test]
#[ignore = "writes PNGs and needs an off-screen GPU"]
fn capture_quick_chat() {
    for size in SIZES {
        let named = |state: &str| format!("{state}-{}", size.0);
        chat_page(size, false, false, |rig, _, _| {
            let mut album = Album::new(size);
            album.add(&mut rig.rt, &named("plain"));
            dictation(rig);
            album.add(&mut rig.rt, &named("thread"));
            let pane = sheet(&rig.rt);
            focus(&mut rig.rt, &pane);
            album.add(&mut rig.rt, &named("identity"));
            press(&mut rig.rt, Key::Text("d".into()));
            album.add(&mut rig.rt, &named("detail"));
        });
        chat_page(size, true, false, |rig, _, _| {
            dictation(rig);
            Album::new(size).add(&mut rig.rt, &named("remote"));
        });
        chat_page(size, false, true, |rig, _, _| {
            Album::new(size).add(&mut rig.rt, &named("busy"));
        });
        chat_page(size, false, false, |rig, chat, _| {
            type_words(&mut rig.rt, chat, "Keep this draft until Studio is back.");
            rig.rt.update(|_, tx| tx.blur());
            rig.link("fa", None);
            rig.until("the chat away", |rig| element(&rig.rt, ALERT).is_some());
            Album::new(size).add(&mut rig.rt, &named("away"));
        });
        chat_page(size, false, false, |rig, _, recorder| {
            let mut album = Album::new(size);
            contested(rig, recorder, (A, "Studio"));
            album.add(&mut rig.rt, &named("last-known"));
            click_row(&mut rig.rt, A, "rival");
            album.add(&mut rig.rt, &named("unavailable"));
        });
    }
    let (mut rig, size) = crate::screen_tests::sessions_rail::chat::proof::narrow();
    Album::new(size).add(&mut rig.rt, "narrow");
}

/// The measured boxes of a session's chat that its Chat pane still has, each by the
/// key of the element drawn for it. A standalone chat page has a head and a column
/// that no pane has; `design-check` names those as missing.
pub(super) fn chat_boxes(rt: &Runtime<App>) -> Vec<(&'static str, String)> {
    vec![
        (".tools#0", "rail-tools".to_owned()),
        (
            ".composer#0",
            crate::screen_tests::sessions_rail::chat::prompt(rt),
        ),
        (".history#0", rows_key(rt)),
        (".flat#0", crate::chat::quick::MORE.to_owned()),
    ]
}

/// The chat states for comparison with reference pictures, which aren't in this
/// repository, in the form `crates/design-check` compares: written by
///
/// `QUICK_PERSONAS_DESIGN_OUT=<folder> cargo test --bin alfonso-desktop -- \
///  --ignored capture_quick_thread`
///
/// as `<folder>/quick-personas/<state>-<width>.png` and `.json` for `thread`,
/// `sort` (the rail's sort menu open over it), `remote`, `busy` and `away`.
#[test]
#[ignore = "writes quick-personas comparison pictures and needs an off-screen GPU"]
fn capture_quick_thread() {
    use crate::rail::panel::{FILTER_BUTTON, PANEL};
    use crate::source::quick_sessions::chats::send::SEND;

    let out = std::path::PathBuf::from(
        std::env::var_os("QUICK_PERSONAS_DESIGN_OUT").expect("set QUICK_PERSONAS_DESIGN_OUT"),
    );
    for size in SIZES {
        let write = |rig: &mut Rig, state: &str, more: &[(&'static str, &str)]| {
            let mut boxes = chat_boxes(&rig.rt);
            boxes.extend(more.iter().map(|(id, key)| (*id, (*key).to_owned())));
            let boxes: Vec<(&str, &str)> =
                boxes.iter().map(|(id, key)| (*id, key.as_str())).collect();
            super::quick_personas::write_state(
                &out,
                &mut rig.rt,
                &format!("{state}-{}", size.0),
                size,
                &boxes,
            );
        };
        chat_page(size, false, false, |rig, _, _| {
            dictation(rig);
            write(rig, "thread", &[(".arrow#0", SEND)]);
        });
        chat_page(size, false, false, |rig, _, _| {
            dictation(rig);
            click_key(&mut rig.rt, FILTER_BUTTON);
            write(rig, "sort", &[(".arrow#0", SEND), (".panel#0", PANEL)]);
        });
        chat_page(size, true, false, |rig, _, _| {
            dictation(rig);
            write(rig, "remote", &[(".arrow#0", SEND)]);
        });
        chat_page(size, false, true, |rig, _, _| {
            // Stop stands where Send does while the box is empty.
            write(rig, "busy", &[(".arrow#0", STOP), (".flat#1", STOP)]);
        });
        chat_page(size, false, false, |rig, chat, _| {
            type_words(&mut rig.rt, chat, "Keep this draft until Studio is back.");
            rig.rt.update(|_, tx| tx.blur());
            rig.link("fa", None);
            rig.until("the chat away", |rig| element(&rig.rt, ALERT).is_some());
            write(
                rig,
                "away",
                &[
                    (".arrow#0", SEND),
                    (".alert#0", ALERT),
                    (".flat#1", crate::chat::quick::CHECK_AGAIN),
                ],
            );
        });
    }
}

/// The texts drawn in `rt`, without the marks the text renderer isolates
/// literal text with, and with the elements that hold them.
fn texts(rt: &Runtime<App>) -> Vec<(String, ElementInfo)> {
    rt.elements()
        .into_iter()
        .filter(|e| !e.exiting)
        .filter_map(|e| {
            let text = e.text.clone()?.replace(['\u{2066}', '\u{2069}'], "");
            Some((text, e))
        })
        .collect()
}

/// At 980 points the sample's answers show whole: each answer marked as text is the
/// reply to the person, its last phrase wraps inside it, and the next reply stands
/// apart under it.
#[test]
fn the_sample_chats_answers_show_whole_at_980() {
    chat_page((980, 640), false, false, |rig, chat, _| {
        let last_phrase = "Both paths point to the same file.";
        assert_eq!(
            crate::screen_tests::sessions_rail::chat::shown_as(rig, chat, last_phrase),
            Some("answer")
        );
        let drawn = texts(&rig.rt);
        let (_, answer) = drawn
            .iter()
            .find(|(text, _)| text.contains(last_phrase))
            .unwrap_or_else(|| panic!("the answer's last phrase drawn: {drawn:?}"));
        assert!(!answer.text_cut, "the answer gives way: {answer:?}");
        let (_, next) = drawn
            .iter()
            .find(|(text, _)| text == LAST_REPLY)
            .expect("the next reply drawn on its own");
        assert!(
            next.rect[1] >= answer.rect[1] + answer.rect[3],
            "the next reply stands under the answer: {answer:?} {next:?}"
        );
    });
}

/// While the sample's reply runs its call, the rows show that call and the chat
/// says it works once, in its rows, with the one Stop in the message box.
#[test]
fn the_sample_chat_says_it_works_once_while_its_call_runs() {
    chat_page((1280, 800), false, true, |rig, chat, _| {
        let drawn = texts(&rig.rt);
        println!(
            "busy texts: {:?}",
            drawn.iter().map(|(text, _)| text).collect::<Vec<_>>()
        );
        let working = drawn
            .iter()
            .filter(|(text, _)| text.starts_with("Working"))
            .count();
        assert_eq!(working, 1, "Working lines drawn");
        let subject = crate::chat::subject::Subject::quick(chat);
        let pane = super::super::chat::pane(&rig.rt);
        let state = &rig.rt.state;
        let row = state.row_for(crate::state::FIRST, pane, &subject, "design.4");
        assert!(row.is_some(), "the running call's row");
        assert!(element(&rig.rt, STOP).is_some());
    });
}

/// While the sample's reply runs its call, the Working line counts from the
/// person's follow-up, by the clock every chat's Working line goes by on live data
/// (when data last arrived), never by the model's minute clock. Both clocks are set
/// here, far apart, so neither the machine's speed nor the time of day decides what
/// is counted.
#[test]
fn the_busy_line_counts_from_the_follow_up_by_the_arrival_clock() {
    chat_page((1280, 800), false, true, |rig, chat, _| {
        let listed = chat.listed();
        let held = rig.rt.state.data.held_chat_list(&listed);
        let entry = held.and_then(|follow| follow.held().entry("design.3"));
        let follow_up = entry
            .and_then(|entry| entry.at_ms)
            .expect("the follow-up held");
        let of = alfonso_chat::list::screens::Reading::own(&listed);
        let elapsed = |s: &App| s.chats_beside.of(&of).unwrap().elapsed.to_string();
        let mut counted = String::new();
        rig.rt.update(|s, _| {
            *s.arrival_clock = follow_up + 20_000;
            s.model.now = follow_up + 600_000;
            s.sync_chat_panes(crate::state::FIRST);
            counted = elapsed(s);
        });
        // From the follow-up: not from its call, a second later, nor from
        // the chat's first message, nor by the model's clock.
        assert_eq!(counted, crate::chat::fold::lasted(20_000));
        assert_ne!(counted, crate::chat::fold::lasted(19_000));
        // The chat's Working line draws the words it holds.
        rig.rt.frame(1. / 60.);
        let held = elapsed(&rig.rt.state);
        let drawn: Vec<String> = texts(&rig.rt)
            .into_iter()
            .map(|(text, _)| text)
            .filter(|text| text.starts_with("Working") || *text == held)
            .collect();
        assert_eq!(drawn, ["Working", held.as_str()]);
    });
}

/// The view the runner names for a command, in the recorded set
/// `phone-reader-view-summary-v1`, whose summary words a command that runs.
const COMMAND_VIEW: &str =
    "tp1:command:2fe5d5329a9a05fcd36f6fbb1182b95b3d58b2a084c0b986bea180654c1fe905:1";

/// At Conversation, which hides the work, the chat's last line says what the
/// call that runs does, in the words of the call's own row, as an Alfonso's
/// chat does. It names the tool of a call that has no such words, and says
/// the session thinks once none runs. An ordinary chat can have the same session
/// id in the same program (OpenCode, say), and what the app holds of that
/// chat's calls words nothing here.
#[test]
fn at_conversation_the_line_names_the_sessions_own_running_call() {
    use crate::source::call_dialog::running::words;
    use alfonso_core::wire::tool_display::Read;
    use alfonso_core::wire::transcript::Running;

    chat_page((1280, 800), false, true, |rig, chat, recorder| {
        let last_line = |rig: &Rig| -> Vec<String> {
            let texts = texts(&rig.rt).into_iter();
            texts
                .filter(|(_, at)| at.path.contains("/now/"))
                .map(|(text, _)| text)
                .collect()
        };
        assert_eq!(last_line(rig)[0], "Working");
        click_key(&mut rig.rt, LEVELS[0]);
        assert_eq!(last_line(rig), ["Checking the test\u{2026}"]);

        // Another call runs, of a view the app holds for the ordinary chat
        // of the same name, whose own line would say "Running".
        let read = Read::Views(vec![COMMAND_VIEW.into()], Default::default());
        let held =
            &include_bytes!("../../../../fixtures/phone-reader-view-summary-v1/02-views.json")[..];
        let pair = chat.pair();
        rig.rt
            .update(|s, _| s.data.call_cache.keep_page(&pair, &read, held.into()));
        let running = Running {
            call_key: OTHER_CALL.into(),
            tool: "command".into(),
            pin: Some(COMMAND_VIEW.into()),
            started_at_ms: None,
        };
        let cache = &rig.rt.state.data.call_cache;
        let ordinary = words(
            &pair,
            &Default::default(),
            Some(&running),
            cache,
            std::iter::empty(),
        );
        assert_eq!(ordinary, "Running");
        let mut says = |running: Value, words: &str| {
            recorder.tells(|list| list.stands(json!({"running": running})));
            rig.until(words, |rig| last_line(rig) == [words]);
        };
        let command = json!({"callKey": OTHER_CALL, "tool": "command", "schemaPin": COMMAND_VIEW});
        says(command, "Using command\u{2026}");
        says(Value::Null, "Thinking\u{2026}");
    });
}

/// The texts drawn inside the chat's rows, and how many elements show there.
fn history(rt: &Runtime<App>) -> (Vec<String>, usize) {
    let area = rect_of(rt, &rows_key(rt)).expect("the rows drawn");
    let inside = |r: [f32; 4]| {
        r[2] > 0.
            && r[3] > 0.
            && r[0] >= area[0]
            && r[1] >= area[1]
            && r[0] + r[2] <= area[0] + area[2] + 0.5
            && r[1] + r[3] <= area[1] + area[3] + 0.5
    };
    let shown: Vec<ElementInfo> = rt
        .elements()
        .into_iter()
        .filter(|e| !e.exiting && inside(e.rect))
        .collect();
    let texts = shown.iter().filter_map(|e| e.text.clone()).collect();
    (texts, shown.len())
}

/// Where the keyboard is in window 1.
fn keyboard(rt: &mut Runtime<App>) -> Option<String> {
    let mut at = None;
    rt.update(|_, tx| at = tx.focused().map(str::to_owned));
    at
}

/// The keys of the header's four levels, and of the panel the level's name
/// opens.
const LEVELS: [&str; 4] = [
    "level-conversation",
    "level-activity",
    "level-work",
    "level-everything",
];
const PANEL: &str = "chat-detail-panel";

/// Each of the four levels, picked by pointer in the header, shows the
/// chat's rows its own way: the read call hidden, as one closed line, open
/// with its file, and open with everything. The header names the level
/// picked, and marks it.
#[test]
fn the_header_shows_the_chat_at_each_level_by_pointer() {
    use alfonso_core::chat_levels::Level;
    chat_page((1280, 800), false, false, |rig, chat, _| {
        assert_eq!(rig.host().chats.level_of(chat), Level::Work);
        let mut seen = Vec::new();
        for (at, level) in Level::ALL.into_iter().enumerate() {
            click_key(&mut rig.rt, LEVELS[at]);
            settle(&mut rig.rt, 3);
            assert_eq!(rig.host().chats.level_of(chat), level);
            assert!(
                texts(&rig.rt).iter().any(|(text, _)| text == level.name()),
                "the header names {level:?}"
            );
            // The level's own dot is the largest.
            let sides = LEVELS.map(|key| rect_of(&rig.rt, key).unwrap()[2]);
            assert!(
                (0..4).all(|one| one == at || sides[one] < sides[at]),
                "{level:?}: {sides:?}"
            );
            seen.push(history(&rig.rt));
        }
        for i in 0..seen.len() {
            for j in i + 1..seen.len() {
                assert_ne!(
                    seen[i],
                    seen[j],
                    "{:?} and {:?} draw the same rows",
                    Level::ALL[i],
                    Level::ALL[j]
                );
            }
        }
        let says = |at: usize, words: &str| seen[at].0.iter().any(|text| text.contains(words));
        assert!(!says(0, "Read 1 file"), "Conversation shows the work");
        assert!(says(1, "Read 1 file") && !says(1, "test-results.txt"));
        assert!(says(2, "test-results.txt"), "Work opens the newest stretch");
    });
}

/// By keyboard, from the chat itself: `d` opens the panel at the levels, the
/// arrows pick a level at once, and Escape closes it with the keyboard back
/// on the chat. The panel offers only what is the session's or the visit's
/// own: the levels and the width, never the person's defaults.
#[test]
fn the_detail_panel_works_by_keyboard_and_changes_only_the_session_and_the_visit() {
    use crate::chat::levels::Width;
    use alfonso_core::chat_levels::Level;
    chat_page((1280, 800), false, false, |rig, chat, _| {
        let settings = |rig: &Rig| {
            let s = &rig.rt.state;
            (
                (*s.chat_levels).clone(),
                s.view_of(crate::state::FIRST).root.clone(),
            )
        };
        let before = settings(rig);
        let pane = sheet(&rig.rt);
        focus(&mut rig.rt, &pane);
        press(&mut rig.rt, Key::Text("d".into()));
        assert!(element(&rig.rt, PANEL).is_some());
        assert_eq!(keyboard(&mut rig.rt).as_deref(), Some("chat-detail-Levels"));
        let drawn: Vec<String> = texts(&rig.rt).into_iter().map(|(text, _)| text).collect();
        for absent in [
            alfonso_core::panes::chat_detail::FOLLOW,
            alfonso_core::panes::chat_detail::ADVANCED,
        ] {
            assert!(!drawn.iter().any(|text| text == absent), "{absent} offered");
        }
        // A session's chat never marks what is to be dropped, so the words for
        // Work don't name that mark, as the page's own chats' do.
        let work = Level::Work.says_without_drops("");
        assert!(!work.contains("dropped") && Level::Work.says("").contains("dropped"));
        assert!(
            drawn.iter().any(|text| text.ends_with(&work)),
            "{work:?} not in {drawn:?}"
        );
        assert!(!drawn.iter().any(|text| text.contains("to be dropped")));
        press(&mut rig.rt, Key::Left);
        assert_eq!(rig.host().chats.level_of(chat), Level::Activity);
        press(&mut rig.rt, Key::Left);
        assert_eq!(rig.host().chats.level_of(chat), Level::Conversation);
        // The next step is the fourth level: the one that follows the
        // person's default, which the page's own chats have, is not here.
        press(&mut rig.rt, Key::Left);
        assert_eq!(rig.host().chats.level_of(chat), Level::Everything);
        press(&mut rig.rt, Key::Right);
        assert_eq!(rig.host().chats.level_of(chat), Level::Conversation);
        press(&mut rig.rt, Key::Tab);
        assert_eq!(keyboard(&mut rig.rt).as_deref(), Some("chat-detail-Width"));
        let width = |rig: &Rig| crate::screen_tests::sessions_rail::chat::visit(&rig.rt).width;
        assert_eq!(width(rig), Width::default());
        press(&mut rig.rt, Key::Right);
        assert_ne!(width(rig), Width::default());
        press(&mut rig.rt, Key::Tab);
        assert_eq!(keyboard(&mut rig.rt).as_deref(), Some("chat-detail-Levels"));
        press(&mut rig.rt, Key::Escape);
        assert!(element(&rig.rt, PANEL).is_none());
        assert_eq!(keyboard(&mut rig.rt), Some(pane));
        assert_eq!(rig.host().chats.level_of(chat), Level::Conversation);
        assert_eq!(settings(rig), before, "the person's settings and the page");
    });
}

/// A level picked in a panel opened over one session, after the window moved
/// to another, changes neither session's level: the panel closes with the
/// session it was opened over.
#[test]
fn a_level_picked_after_the_window_moves_to_another_session_changes_nothing() {
    use alfonso_core::chat_levels::Level;
    chat_page((1280, 800), false, false, |rig, chat, _| {
        click_key(&mut rig.rt, "chat-detail-open");
        assert!(element(&rig.rt, PANEL).is_some());
        let notes = crate::source::quick_sessions::tests::row_key(A, "notes");
        let other = alfonso_core::wire::quick_chat::QuickChatKey::of_row(
            rig.host().engine().row(&notes).expect("the notes row"),
        );
        assert_ne!(&other, chat, "the other session is a chat of its own");
        rig.rt.update(move |s, _| {
            assert!(crate::source::quick_sessions::area::open_chat(
                s,
                crate::state::FIRST,
                &notes
            ));
        });
        settle(&mut rig.rt, 3);
        assert!(element(&rig.rt, PANEL).is_none(), "the panel stayed open");
        rig.rt.update(|s, _| {
            assert!(!crate::source::quick_sessions::chats::set_level(
                s,
                crate::state::FIRST,
                &chat.clone(),
                Level::Conversation
            ));
        });
        assert_eq!(rig.host().chats.level_of(chat), Level::Work);
        assert_eq!(rig.host().chats.level_of(&other), Level::Work);
    });
}
