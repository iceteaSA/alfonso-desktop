use std::cell::RefCell;

use alfonso_core::gate::Gate;
use alfonso_core::sign_ins::uses::Section;
use alfonso_core::sign_ins::{
    state::{Close, Effect, InventoryWatch, Read, SessionWatch, WriteBody, WriteId, WriteKind},
    words,
};
use rune::{ClipboardContent, Key, KeyEvent, Runtime};
use serde_json::{Value, json};
use subc_client_rs::CallError;

use super::{
    App, TITLE, after_commits, click, focused, in_sight, key, labelled, pane_key, rect_of, row_key,
    text, wait, window_of, words as drawn,
};
use crate::panes::document::outside;
use crate::panes::sign_ins::{
    self, actions, add,
    route::{self, Arrival},
    scenes, session,
};

mod goes_on;
mod other_account;
mod status_card;

#[derive(Default)]
struct Recording {
    reads: Vec<Read>,
    writes: Vec<(WriteId, WriteKind, Option<Value>)>,
    inventory: Option<InventoryWatch>,
    session: Option<SessionWatch>,
}

thread_local! {
    static ROUTE: RefCell<Recording> = RefCell::new(Recording::default());
}

fn record(effect: Effect) {
    ROUTE.with_borrow_mut(|route| match effect {
        Effect::Read(read) => route.reads.push(read),
        Effect::WatchSession(watch) => route.session = Some(watch),
        Effect::WatchInventory(watch) => route.inventory = Some(watch),
        Effect::Write { id, kind, body } => {
            let body = match body {
                WriteBody::Plain((_, _, body)) => Some(serde_json::from_slice(&body).unwrap()),
                WriteBody::Secret(_) | WriteBody::Key(_) => None,
            };
            route.writes.push((id, kind, body));
        }
        Effect::OpenPage(_) | Effect::CopyText(_) => panic!("a window effect went to the route"),
    });
}

fn window() -> Runtime<App> {
    window_with(vec![
        json!({"provider":"openai","id":"chatgpt:openai","display_name":"ChátGPT","mode":"browser","device_option":true,"account_id":"none"}),
        json!({"provider":"openai","id":"apikey:openai","display_name":"OpenAI","mode":"key","device_option":false,"account_id":"none"}),
        json!({"provider":"cloudflare-workers-ai","id":"apikey:cloudflare-workers-ai","display_name":"Cloudflare Workers AI","mode":"key","device_option":false,"account_id":"required"}),
    ])
}

fn window_with(providers: Vec<Value>) -> Runtime<App> {
    let mut rt = window_of((1250., 920.));
    rt.use_clipboard(&rune::clipboard::memory());
    ROUTE.with_borrow_mut(|route| *route = Recording::default());
    rt.update(|s, _| {
        s.show_view_keyed(TITLE);
        *s.windows.first_mut().gate = Gate::settled(crate::gate::now(s));
        s.documents.outside = Some(Vec::new());
        let (vault, watch) = scenes::inventory_and_watch(place_rows(), false, providers);
        s.panes.sign_ins.vault = vault;
        record(Effect::WatchInventory(watch));
        s.panes.sign_ins.run_effect = Some(|_, effect, _| record(effect));
    });
    wait(&mut rt, "the inventory took focus", |rt| {
        focused(rt) == Some(pane_key(1))
    });
    rt
}

/// The vault's list in [`window`]: an account that needs a new sign-in and
/// a key the provider refused.
fn place_rows() -> Vec<Value> {
    vec![
        scenes::connector(
            "test-account",
            "ChatGPT",
            "ai_models",
            "needs_sign_in",
            Some("openai"),
            false,
        ),
        scenes::connector(
            "test-key",
            "Cloudflare Workers AI",
            "ai_models",
            "key_refused",
            Some("cloudflare-workers-ai"),
            true,
        ),
    ]
}

fn press(rt: &mut Runtime<App>, control: &str) {
    wait(rt, control, |rt| rect_of(rt, control).is_some());
    let rect = rect_of(rt, control).unwrap();
    click(rt, rect);
}

fn reply(rt: &mut Runtime<App>, id: WriteId, payload: Value) {
    rt.update(move |s, tx| {
        route::apply(
            s,
            Arrival::Write(
                id,
                WriteKind::Start,
                Ok(serde_json::to_vec(&payload).unwrap()),
            ),
            tx,
        );
    });
}

fn event(rt: &mut Runtime<App>, payload: Value) {
    let watch = ROUTE.with_borrow(|route| route.session.clone().expect("the session was watched"));
    rt.update(move |s, tx| {
        route::apply(
            s,
            Arrival::Session(watch, Ok(serde_json::to_vec(&payload).unwrap())),
            tx,
        );
    });
}

fn last_start() -> WriteId {
    ROUTE.with_borrow(|route| {
        route
            .writes
            .iter()
            .rfind(|(_, kind, _)| *kind == WriteKind::Start)
            .unwrap()
            .0
    })
}

fn writes() -> Vec<WriteKind> {
    ROUTE.with_borrow(|route| route.writes.iter().map(|(_, kind, _)| *kind).collect())
}

fn refresh(rt: &mut Runtime<App>, reply: Value) {
    let watch = ROUTE.with_borrow(|route| route.inventory.unwrap());
    rt.update(move |s, tx| {
        let body = br#"{"kind":"changed","epoch":"test","seq":1,"version":"1"}"#.to_vec();
        route::apply(s, Arrival::Inventory(watch, body), tx);
    });
    let read = ROUTE.with_borrow(|route| {
        route
            .reads
            .last()
            .cloned()
            .expect("the notice read the list")
    });
    answer_list(rt, read, reply);
}

/// Answers `read`, a read of the vault's list, with `reply`.
fn answer_list(rt: &mut Runtime<App>, read: Read, reply: Value) {
    rt.update(move |s, tx| {
        route::apply(
            s,
            Arrival::Read(read, Ok(serde_json::to_vec(&reply).unwrap())),
            tx,
        );
    });
}

fn start_row(rt: &mut Runtime<App>, id: &str, action: &str) -> WriteId {
    press(
        rt,
        &format!("{}-{action}", row_key(1, Section::AiModels, id)),
    );
    last_start()
}

#[test]
fn sign_in_window_removal_keeps_the_row_after_decline_or_no_answer() {
    let mut rt = window();
    rt.window_focus(true);
    rt.frame(0.);
    let name = format!("{}-name", row_key(1, Section::AiModels, "test-account"));
    let disclose = format!("{}-disclose", row_key(1, Section::AiModels, "test-account"));
    let remove = format!("{}-remove", row_key(1, Section::AiModels, "test-account"));
    let hold = sign_ins::detail::hold_key(
        1,
        &alfonso_core::sign_ins::uses::Listing::new(Section::AiModels, "test-account"),
        None,
    );
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../../fixtures/desktop-vault-actions-v2/desktop-vault-removal.json"
    ))
    .unwrap();
    let removal = &fixture["operator.op"]["admin.remove"];

    press(&mut rt, &disclose);
    for (count, (outcome, notice)) in [
        ("declined", Some("You didn’t confirm. Nothing was deleted.")),
        (
            "timeout",
            Some("No answer from Verify it’s you yet. Look at the list before trying again."),
        ),
        ("confirmed", None),
    ]
    .into_iter()
    .enumerate()
    {
        press(&mut rt, &remove);
        wait(&mut rt, "the remove hold took focus", |rt| {
            focused(rt).as_deref() == Some(&hold)
        });
        assert!(drawn(
            &rt,
            "After the hold, this computer asks you to verify it\u{2019}s you."
        ));
        key(&mut rt, Key::Enter);
        assert!(rt.state.panes.sign_ins.vault.hold_timer().is_some());
        assert_eq!(writes().len(), count, "the hold has only just started");
        for _ in 0..100 {
            if writes().len() > count {
                break;
            }
            rt.frame(0.05);
        }
        rt.key_up(KeyEvent {
            key: Key::Enter,
            mods: Default::default(),
        });
        rt.frame(0.);
        let id = ROUTE.with_borrow(|route| {
            assert_eq!(route.writes.len(), count + 1, "one completed hold sends one write");
            let (id, kind, body) = &route.writes[count];
            assert_eq!(*kind, WriteKind::Remove);
            assert_eq!(
                *body,
                Some(json!({"method":"operator.op", "params":{"op":"admin.remove", "v":1, "id":"test-account"}}))
            );
            *id
        });
        let body = if outcome == "timeout" {
            Err(CallError::OutcomeUnknown(
                "request timed out after 60 s".into(),
            ))
        } else {
            Ok(serde_json::to_vec(&removal[outcome]["body"]).unwrap())
        };
        let reads = ROUTE.with_borrow(|route| route.reads.len());
        rt.update(move |s, tx| {
            route::apply(s, Arrival::Write(id, WriteKind::Remove, body), tx);
        });
        // Without an answer the list says whether the row is gone, and the
        // row takes the next press once it has been read.
        let reads = ROUTE.with_borrow(|route| route.reads[reads..].to_vec());
        assert_eq!(reads.len(), usize::from(outcome != "declined"), "{outcome}");
        if outcome == "timeout" {
            answer_list(&mut rt, reads[0].clone(), json!({"rows": place_rows()}));
        }
        if let Some(notice) = notice {
            wait(&mut rt, notice, |rt| drawn(rt, notice));
            assert!(rect_of(&rt, &name).is_some());
            assert_eq!(writes(), vec![WriteKind::Remove; count + 1]);
        }
    }

    assert!(
        rt.state
            .panes
            .sign_ins
            .vault
            .row_notice("test-account")
            .is_none()
    );
    assert!(
        rect_of(&rt, &name).is_some(),
        "the inventory is authoritative"
    );
    let other = scenes::connector(
        "test-key",
        "Cloudflare Workers AI",
        "ai_models",
        "key_refused",
        Some("cloudflare-workers-ai"),
        true,
    );
    refresh(&mut rt, json!({"rows": [other]}));
    wait(
        &mut rt,
        "the inventory no longer shows the confirmed removal",
        |rt| rect_of(rt, &name).is_none(),
    );
    assert!(
        rect_of(
            &rt,
            &format!("{}-name", row_key(1, Section::AiModels, "test-key"))
        )
        .is_some()
    );
    assert_eq!(writes(), [WriteKind::Remove; 3]);
}

#[test]
fn sign_in_window_look_only_blocks_route_links_and_clipboard() {
    let mut rt = window();
    let id = start_row(&mut rt, "test-account", "sign-in-again");
    rt.update(|s, _| s.windows.first_mut().gate.look_only());
    outside::start_recording_copies();
    reply(
        &mut rt,
        id,
        json!({"session":"device","mode":"device","url":"https://device.example/","user_code":"CODE"}),
    );
    wait(&mut rt, "the device controls rendered", |rt| {
        rect_of(rt, session::COPY).is_some()
    });
    press(&mut rt, session::COPY);
    press(&mut rt, session::COPY_LINK);
    press(&mut rt, session::PAGE);
    key(&mut rt, Key::Escape);
    // Even an effect already authorized before the window went look-only
    // must stop at the window's dispatch boundary, not just at the gate.
    rt.update(|s, tx| {
        actions::emit(
            s,
            Some(Effect::Write {
                id,
                kind: WriteKind::Start,
                body: WriteBody::Plain(alfonso_core::wire::login::start_request(
                    alfonso_core::wire::login::Start::Replace {
                        id: "test-account",
                        synced: None,
                    },
                )),
            }),
            tx,
        );
    });
    assert_eq!(
        writes(),
        [WriteKind::Start],
        "a look-only window dispatched a vault write"
    );
    assert!(
        rt.state.documents.outside.as_ref().unwrap().is_empty(),
        "a look-only window opened a link"
    );
    assert!(
        outside::finish_recording_copies().is_empty(),
        "a look-only window copied the code"
    );
}

#[test]
fn sign_in_window_opens_only_the_current_admitted_page_once() {
    let mut rt = window();
    let old = start_row(&mut rt, "test-account", "sign-in-again");
    key(&mut rt, Key::Escape);
    key(&mut rt, Key::Left);
    let current = start_row(&mut rt, "test-account", "sign-in-again");
    reply(
        &mut rt,
        old,
        json!({"session":"old","mode":"loopback","url":"https://stale.example/"}),
    );
    let device = json!({"session":"current","mode":"device","url":"https://device.example/","url_complete":"https://device.example/full","user_code":"CODE"});
    reply(&mut rt, current, device.clone());
    wait(&mut rt, "the admitted page can be opened", |rt| {
        rect_of(rt, session::PAGE).is_some()
    });
    reply(&mut rt, current, device);
    for _ in 0..4 {
        rt.frame(1. / 60.);
    }
    let opened = || outside::Action::Web("https://device.example/full".into());
    assert!(rt.state.documents.outside.as_ref().unwrap().is_empty());
    let clipboard = rune::clipboard::memory();
    rt.use_clipboard(&clipboard);
    outside::start_recording_copies();
    press(&mut rt, session::COPY_LINK);
    assert_eq!(
        outside::finish_recording_copies(),
        ["https://device.example/"]
    );
    assert!(rt.state.documents.outside.as_ref().unwrap().is_empty());
    press(&mut rt, session::PAGE);
    assert_eq!(
        rt.state.documents.outside.as_deref(),
        Some([opened()].as_slice()),
        "Open browser opens the current admitted page once"
    );
    key(&mut rt, Key::Escape);
    key(&mut rt, Key::Left);
    let next = start_row(&mut rt, "test-account", "sign-in-again");
    reply(
        &mut rt,
        next,
        json!({"session":"bad-url","mode":"paste","url":"http://device.example/"}),
    );
    wait(&mut rt, "the paste field rendered", |rt| {
        rect_of(rt, session::SECRET).is_some()
    });
    assert!(rect_of(&rt, session::PAGE).is_none());
    assert!(rect_of(&rt, session::COPY_LINK).is_none());
    assert_eq!(rt.state.documents.outside.as_ref().unwrap().len(), 1);
}

#[test]
fn sign_in_window_copies_the_device_code_once_per_press() {
    let mut rt = window();
    let clipboard = rune::clipboard::memory();
    rt.use_clipboard(&clipboard);
    clipboard.set_text("unchanged");
    outside::start_recording_copies();
    let id = start_row(&mut rt, "test-account", "sign-in-again");
    reply(
        &mut rt,
        id,
        json!({"session":"device","mode":"device","user_code":"CODE"}),
    );
    wait(&mut rt, "the copy control rendered", |rt| {
        labelled(rt, words::COPY_CODE).is_some()
    });
    assert_eq!(clipboard.content().unwrap().text(), "unchanged");
    text(&mut rt, "c");
    assert_eq!(clipboard.content().unwrap().text(), "CODE");
    press(&mut rt, session::COPY);
    for _ in 0..4 {
        rt.frame(1. / 60.);
    }
    assert_eq!(
        outside::finish_recording_copies(),
        ["CODE", "CODE"],
        "each copy press must produce exactly one clipboard write"
    );
}

#[test]
fn sign_in_window_rejected_key_stays_empty_and_retry_starts_a_new_session() {
    let mut rt = window();
    let first = start_row(&mut rt, "test-key", "replace-key");
    reply(&mut rt, first, json!({"session":"one","mode":"key"}));
    wait(&mut rt, "the key field took focus", |rt| {
        focused(rt).as_deref() == Some(session::SECRET)
    });
    let sentinel = "test-secret-not-a-key";
    rt.paste_content(ClipboardContent::new(sentinel));
    wait(&mut rt, "typing put text in the secure field", |rt| {
        !rt.state.panes.sign_ins.secret.empty()
    });
    let accessibility = rt.accessibility_json().to_string();
    assert!(
        accessibility.contains(words::HIDDEN_VALUE),
        "the accessible field must say its value is hidden: {accessibility}"
    );
    assert!(
        !accessibility.contains(sentinel),
        "the accessible field held a typed key"
    );
    assert!(
        !format!("{:?}", rt.elements()).contains(sentinel),
        "the element dump held a typed key"
    );
    key(&mut rt, Key::Command('z'));
    assert!(
        !rt.state.panes.sign_ins.secret.empty(),
        "undo reached the secure editor"
    );
    key(&mut rt, Key::Enter);
    assert_eq!(writes(), [WriteKind::Start, WriteKind::Complete]);
    assert!(
        rt.state.panes.sign_ins.secret.empty(),
        "the request is still in flight, but the field retained the key"
    );
    key(&mut rt, Key::Enter);
    assert_eq!(writes(), [WriteKind::Start, WriteKind::Complete]);
    event(&mut rt, json!({"event":"failed","reason":"key_rejected"}));
    wait(&mut rt, "the retry replaced Save the key", |rt| {
        rect_of(rt, session::RETRY).is_some()
    });
    assert!(rect_of(&rt, session::SUBMIT).is_none());
    assert!(rt.state.panes.sign_ins.secret.empty());
    press(&mut rt, session::RETRY);
    let second = last_start();
    assert_ne!(first, second);
    assert_eq!(
        writes(),
        [WriteKind::Start, WriteKind::Complete, WriteKind::Start]
    );
    ROUTE.with_borrow(|route| {
        assert_eq!(
            route.writes[0].2, route.writes[2].2,
            "retry must use the exact same row form"
        );
    });
    reply(&mut rt, second, json!({"session":"two","mode":"key"}));
    wait(&mut rt, "the new empty key field took focus", |rt| {
        focused(rt).as_deref() == Some(session::SECRET)
    });
    assert!(rt.state.panes.sign_ins.secret.empty());
    text(&mut rt, "discard instead");
    assert!(!rt.state.panes.sign_ins.secret.empty());
    key(&mut rt, Key::Escape);
    wait(&mut rt, "Escape closed the live panel", |rt| {
        rt.state.panes.sign_ins.vault.panel().is_none()
    });
    assert!(rt.state.panes.sign_ins.secret.empty());
    assert_eq!(writes().last(), Some(&WriteKind::Cancel));
}

#[test]
fn sign_in_window_add_filters_by_name_and_retries_the_chosen_entry_form() {
    let mut rt = window();
    key(&mut rt, Key::Tab);
    if focused(&rt).as_deref() != Some("sign-ins-add") {
        for _ in 0..24 {
            key(&mut rt, Key::Tab);
            if focused(&rt).as_deref() == Some("sign-ins-add") {
                break;
            }
        }
    }
    assert_eq!(
        focused(&rt).as_deref(),
        Some("sign-ins-add"),
        "Tab must reach Add"
    );
    key(&mut rt, Key::Enter);
    wait(&mut rt, "the search field took focus", |rt| {
        focused(rt).as_deref() == Some(add::SEARCH)
    });
    text(&mut rt, "CHATGPT");
    wait(
        &mut rt,
        "the accent-insensitive search narrowed the list",
        |rt| {
            rect_of(rt, "sign-ins-provider-chatgpt:openai-pick").is_some()
                && rect_of(rt, "sign-ins-provider-apikey:openai-pick").is_none()
        },
    );
    press(&mut rt, "sign-ins-use-code");
    press(&mut rt, "sign-ins-start-add");
    let first = last_start();
    reply(
        &mut rt,
        first,
        json!({"session":"one","mode":"device","user_code":"CODE"}),
    );
    event(&mut rt, json!({"event":"failed","reason":"expired"}));
    wait(&mut rt, "Try again appeared after the ending", |rt| {
        labelled(rt, words::TRY_AGAIN).is_some()
    });
    text(&mut rt, "s");
    assert_eq!(writes(), [WriteKind::Start, WriteKind::Start]);
    ROUTE.with_borrow(|route| {
        let body = route.writes[0].2.as_ref().unwrap();
        assert_eq!(
            body["params"],
            json!({"provider":"openai","id":"chatgpt:openai","device":true,"replace":false})
        );
        assert_eq!(route.writes[0].2, route.writes[1].2);
    });
}

#[test]
fn sign_in_window_add_collects_account_id_before_start_and_shows_it_read_only() {
    let mut rt = window();
    press(&mut rt, "sign-ins-add");
    wait(&mut rt, "the search field took focus", |rt| {
        focused(rt).as_deref() == Some(add::SEARCH)
    });
    text(&mut rt, "cloudflare");
    wait(&mut rt, "Account id was required", |rt| {
        rect_of(rt, "sign-ins-account-id").is_some()
    });
    key(&mut rt, Key::Enter);
    assert!(writes().is_empty());
    press(&mut rt, "sign-ins-account-id");
    text(&mut rt, " account ");
    key(&mut rt, Key::Enter);
    let id = last_start();
    ROUTE.with_borrow(|route| {
        assert_eq!(
            route.writes[0].2.as_ref().unwrap()["params"]["account_id"],
            "account"
        )
    });
    reply(&mut rt, id, json!({"session":"one","mode":"key"}));
    wait(&mut rt, "the Account id is shown after start", |rt| {
        drawn(rt, "account")
    });
    assert!(
        rect_of(&rt, "sign-ins-account-id").is_none(),
        "the submitted Account id is still editable"
    );
    key(&mut rt, Key::Escape);
    assert_eq!(writes(), [WriteKind::Start, WriteKind::Cancel]);
}

#[test]
fn sign_in_window_refused_escape_keeps_the_panel_but_clears_the_secret() {
    let mut rt = window();
    let id = start_row(&mut rt, "test-key", "replace-key");
    reply(&mut rt, id, json!({"session":"one","mode":"key"}));
    wait(&mut rt, "the key field took focus", |rt| {
        focused(rt).as_deref() == Some(session::SECRET)
    });
    text(&mut rt, "not retained");
    rt.update(|s, _| *s.windows.first_mut().gate = Gate::just_activated(crate::gate::now(s)));
    key(&mut rt, Key::Escape);
    assert!(rt.state.panes.sign_ins.vault.panel().is_some());
    assert!(rt.state.panes.sign_ins.secret.empty());
    assert_eq!(writes(), [WriteKind::Start]);
    rt.update(|s, tx| sign_ins::leave(s, Close::Window, tx));
    assert!(rt.state.panes.sign_ins.vault.panel().is_none());
    assert_eq!(
        writes(),
        [WriteKind::Start],
        "closing a window proceeds even when cancellation is refused"
    );
}

#[test]
fn sign_in_window_clears_a_typed_key_when_the_vault_stops_recognising_the_app() {
    let mut rt = window();
    let id = start_row(&mut rt, "test-key", "replace-key");
    reply(&mut rt, id, json!({"session":"one","mode":"key"}));
    wait(&mut rt, "the key field took focus", |rt| {
        focused(rt).as_deref() == Some(session::SECRET)
    });
    text(&mut rt, "not retained");
    assert!(!rt.state.panes.sign_ins.secret.empty());
    refresh(&mut rt, json!({"result":{"error":{"code":"not_found"}}}));
    wait(
        &mut rt,
        "the unrecognised notice replaced the key panel",
        |rt| drawn(rt, words::UNRECOGNISED_TITLE),
    );
    assert!(rt.state.panes.sign_ins.secret.empty());
    assert!(rt.state.panes.sign_ins.vault.panel().is_none());
    assert!(rect_of(&rt, session::SECRET).is_none());
    assert_eq!(writes(), [WriteKind::Start]);
    ROUTE.with_borrow(|route| {
        assert_eq!(route.reads.len(), 1);
        assert_eq!(route.reads[0].generation, id.generation);
    });
}

#[test]
fn sign_in_window_opens_the_saved_add_row_when_the_inventory_first_lists_it() {
    let mut rt = window();
    press(&mut rt, "sign-ins-add");
    wait(&mut rt, "the search field took focus", |rt| {
        focused(rt).as_deref() == Some(add::SEARCH)
    });
    text(&mut rt, "openai");
    wait(&mut rt, "both OpenAI entries were offered", |rt| {
        rect_of(rt, "sign-ins-provider-apikey:openai-pick").is_some()
            && rect_of(rt, "sign-ins-provider-chatgpt:openai-pick").is_some()
    });
    press(&mut rt, "sign-ins-provider-apikey:openai-pick");
    press(&mut rt, "sign-ins-start-add");
    ROUTE.with_borrow(|route| {
        assert_eq!(
            route.writes[0].2.as_ref().unwrap()["params"]["id"],
            "apikey:openai"
        )
    });
    reply(&mut rt, last_start(), json!({"session":"one","mode":"key"}));
    event(
        &mut rt,
        json!({"event":"done","id":"new-key","identity":{},"notes":["key_unvalidated","plan_unavailable"]}),
    );
    assert!(rt.state.panes.sign_ins.vault.panel().is_none());
    assert!(rt.state.panes.sign_ins.vault.opened_row().is_none());
    refresh(
        &mut rt,
        json!({"result":{"rows":[scenes::connector("new-key","OpenAI","ai_models","ok",Some("openai"),true)]}}),
    );
    let note = "Saved. OpenAI has no way to check a key, so it was saved unchecked.";
    wait(
        &mut rt,
        "the first inventory reply opens the saved row with notes",
        |rt| drawn(rt, note),
    );
    assert_eq!(rt.state.panes.sign_ins.vault.opened_row(), Some("new-key"));
    assert!(drawn(
        &rt,
        "The vault couldn’t find the plan. Set it yourself if you want it shown."
    ));
    key(&mut rt, Key::Left);
    wait(&mut rt, "closing the saved row clears the notes", |rt| {
        !drawn(rt, note)
    });
}

#[test]
fn sign_in_window_add_mounts_only_a_few_rows_of_a_long_provider_list() {
    let mut rt = window();
    rt.update(|s, _| {
        s.panes.sign_ins.vault = scenes::inventory_with(Vec::new(), false, (0..400).map(|i| json!({
            "id":format!("sample:{i}"), "provider":"sample", "display_name":format!("ProviderWithALongName{i}LongEnoughToTakeMostOfTheRow"),
            "mode":"key", "account_id":"none", "device_option":false,
        })).collect());
    });
    press(&mut rt, "sign-ins-add");
    wait(
        &mut rt,
        "the first virtual provider mounted and search took focus",
        |rt| {
            rect_of(rt, "sign-ins-provider-sample:0-pick").is_some()
                && focused(rt).as_deref() == Some(add::SEARCH)
        },
    );
    let mounted = |rt: &Runtime<App>| {
        rt.elements()
            .into_iter()
            .filter(|e| e.role == "option" && !e.exiting && e.path.contains("sign-ins-providers"))
            .count()
    };
    assert!(
        (1..25).contains(&mounted(&rt)),
        "the Add list mounted {} rows",
        mounted(&rt)
    );
    assert!(rect_of(&rt, "sign-ins-provider-sample:399-pick").is_none());
    after_commits(&mut rt);
    assert!(
        in_sight(&rt, "sign-ins-provider-sample:0-pick"),
        "the first provider left sight at rest"
    );
    assert!(
        (1..25).contains(&mounted(&rt)),
        "at rest the Add list kept {} rows built",
        mounted(&rt)
    );
    // Nothing is picked until a key picks it: the first Down picks the
    // first row, and each later one the next.
    for _ in 0..20 {
        key(&mut rt, Key::Down);
    }
    let reached = "sign-ins-provider-sample:19-pick";
    wait(
        &mut rt,
        "Down brought the picked provider into sight",
        |rt| in_sight(rt, reached),
    );
    after_commits(&mut rt);
    assert!(
        in_sight(&rt, reached),
        "the picked provider left sight at rest"
    );
    assert!(
        (1..25).contains(&mounted(&rt)),
        "at rest after Down the Add list kept {} rows built",
        mounted(&rt)
    );
    text(&mut rt, "Name399Long");
    wait(
        &mut rt,
        "filtering mounted the formerly offscreen provider",
        |rt| rect_of(rt, "sign-ins-provider-sample:399-pick").is_some(),
    );
    assert_eq!(mounted(&rt), 1);
}

#[test]
fn sign_in_window_sample_panels_show_their_words_controls_order_and_focus() {
    type Case = (
        &'static str,
        (f32, f32),
        &'static str,
        &'static [&'static str],
        &'static [&'static str],
        Option<&'static str>,
    );
    let cases: &[Case] = &[
        (
            "07-browser",
            (1760., 1436.),
            "Finish signing in to ChatGPT in your browser",
            &[
                session::SECRET,
                session::SUBMIT,
                session::PAGE,
                session::COPY_LINK,
                session::CLOSE,
            ],
            &[session::RETRY, session::COPY],
            None,
        ),
        (
            "08-code",
            (1760., 1404.),
            "WDJB-MJHT",
            &[
                session::COPY,
                session::PAGE,
                session::COPY_LINK,
                session::CLOSE,
            ],
            &[session::SECRET, session::SUBMIT],
            None,
        ),
        (
            "09-expired",
            (1760., 1324.),
            "It wasn’t finished within 5 minutes, so the vault stopped waiting. Nothing was changed.",
            &[session::RETRY, session::CLOSE],
            &[session::SECRET, session::PAGE, session::SUBMIT],
            None,
        ),
        (
            "10-key",
            (1760., 1404.),
            "A new key for Cloudflare Workers AI",
            &[session::SECRET, session::SUBMIT, session::CLOSE],
            &[session::PAGE, session::COPY, "sign-ins-account-id"],
            Some(session::SECRET),
        ),
        (
            "11-key-refused",
            (1760., 1404.),
            "Cloudflare refused this key, so nothing was saved. Check the key and try again.",
            &[session::SECRET, session::RETRY, session::CLOSE],
            &[session::PAGE, session::SUBMIT, "sign-ins-account-id"],
            Some(session::SECRET),
        ),
        (
            "12-add",
            (1760., 1436.),
            words::ADD_TITLE,
            &[add::SEARCH, "sign-ins-start-add", add::CANCEL],
            &[session::SECRET, session::SUBMIT, session::PAGE],
            Some(add::SEARCH),
        ),
        (
            "13-added",
            (1760., 1324.),
            "Saved. OpenRouter has no way to check a key, so it was saved unchecked.",
            &[],
            &[session::SECRET, session::RETRY, session::COPY],
            None,
        ),
    ];
    for &(scene, size, line, present, absent, focus) in cases {
        let mut rt = window_of(size);
        let show = crate::scene_table::picture_scenes()
            .iter()
            .find(|(name, _)| *name == scene)
            .unwrap()
            .1;
        rt.update(|s, _| show(s));
        let expected = focus.map_or_else(|| pane_key(1), str::to_owned);
        wait(&mut rt, scene, |rt| {
            drawn(rt, line) && focused(rt).as_deref() == Some(&expected)
        });
        for control in present {
            assert!(
                rect_of(&rt, control).is_some(),
                "{scene}: missing {control}"
            );
        }
        for control in absent {
            assert!(
                rect_of(&rt, control).is_none(),
                "{scene}: unexpectedly offered {control}"
            );
        }
        assert_eq!(focused(&rt), Some(expected), "{scene}: initial focus");
        // In the order of the names shown: ChatGPT, Claude, Cloudflare, OpenAI.
        let positions = ["chatgpt", "claude", "cf", "openai"].map(|id| {
            rect_of(
                &rt,
                &format!("{}-disclose", row_key(1, Section::AiModels, id)),
            )
            .unwrap()[1]
        });
        assert!(
            positions.windows(2).all(|pair| pair[0] < pair[1]),
            "{scene}: inventory rows changed order"
        );
        assert!(
            rt.state.windows.first().gate.looks_only(),
            "{scene}: a preview must be look-only"
        );
    }
}

fn safety_samples() -> Value {
    serde_json::from_str(include_str!(
        "../../../../fixtures/vault-safety-settings-v1/vault-safety-settings.json"
    ))
    .unwrap()
}

/// The recorded catalog's rows for `ids`, at the vault's `setting`.
fn safety_rows(setting: &str, ids: &[&str]) -> Vec<Value> {
    let samples = safety_samples();
    let rows = samples["login.providers"][setting]["reply"]["body"]["result"]["providers"]
        .as_array()
        .unwrap();
    ids.iter()
        .map(|id| rows.iter().find(|row| row["id"] == *id).unwrap().clone())
        .collect()
}

fn media_window(setting: &str) -> Runtime<App> {
    let mut rt = window_with(safety_rows(
        setting,
        &["apikey:anthropic", "apikey:openai", "chatgpt:openai"],
    ));
    press(&mut rt, "sign-ins-add");
    wait(&mut rt, "the search field took focus", |rt| {
        focused(rt).as_deref() == Some(add::SEARCH)
    });
    rt
}

fn pick(rt: &mut Runtime<App>, id: &str) {
    press(rt, &format!("sign-ins-provider-{id}-pick"));
    rt.frame(0.);
}

/// Moves the keyboard to the voice-and-media switch with Tab.
fn tab_to_switch(rt: &mut Runtime<App>) {
    for _ in 0..24 {
        if focused(rt).as_deref() == Some(add::MEDIA) {
            return;
        }
        key(rt, Key::Tab);
    }
    assert_eq!(
        focused(rt).as_deref(),
        Some(add::MEDIA),
        "Tab must reach the switch"
    );
}

fn start_params() -> Value {
    ROUTE.with_borrow(|route| {
        route
            .writes
            .iter()
            .rfind(|(_, kind, _)| *kind == WriteKind::Start)
            .and_then(|(_, _, body)| body.clone())
            .unwrap()["params"]
            .clone()
    })
}

#[test]
fn sign_in_window_add_offers_the_media_switch_only_where_the_vault_asks() {
    let mut rt = media_window("ask");
    pick(&mut rt, "apikey:openai");
    wait(&mut rt, "the switch showed for the marked key", |rt| {
        rect_of(rt, add::MEDIA).is_some()
    });
    assert!(drawn(&rt, words::MEDIA_SWITCH));
    assert!(drawn(&rt, words::MEDIA_NOTE));
    for id in ["chatgpt:openai", "apikey:anthropic"] {
        pick(&mut rt, id);
        wait(&mut rt, "the switch left with the marked key", |rt| {
            rect_of(rt, add::MEDIA).is_none()
        });
        assert!(!drawn(&rt, words::MEDIA_NOTE), "{id}");
    }

    // Picking another entry clears the switch: turned on, then away and
    // back, it is off again.
    pick(&mut rt, "apikey:openai");
    press(&mut rt, add::MEDIA);
    pick(&mut rt, "chatgpt:openai");
    pick(&mut rt, "apikey:openai");
    press(&mut rt, "sign-ins-start-add");
    assert_eq!(start_params()["media"], false);
    key(&mut rt, Key::Escape);

    // An entry the vault doesn't ask about sends nothing new.
    press(&mut rt, "sign-ins-add");
    pick(&mut rt, "apikey:anthropic");
    press(&mut rt, "sign-ins-start-add");
    assert_eq!(
        start_params(),
        json!({"provider":"anthropic", "id":"apikey:anthropic", "replace":false})
    );
    assert_eq!(writes(), [WriteKind::Start, WriteKind::Start]);

    // While the vault is set to decide by itself, no row offers it.
    let mut rt = media_window("automatic");
    pick(&mut rt, "apikey:openai");
    for _ in 0..5 {
        rt.frame(1. / 60.);
    }
    assert!(rect_of(&rt, add::MEDIA).is_none());
    press(&mut rt, "sign-ins-start-add");
    assert_eq!(
        start_params(),
        json!({"provider":"openai", "id":"apikey:openai", "replace":false})
    );
}

/// Each answer sends the recorded `login.start`, but for the id: the
/// samples name their keys with a label, and the list starts the catalog's
/// entry itself. The session then plays back the recorded watch.
#[test]
fn sign_in_window_add_sends_each_recorded_media_answer_and_words_a_declined_one() {
    let samples = safety_samples();
    let declined = "Saved. It isn’t used for voice and media.";
    for (case, on, saved, not_saved) in [
        ("media_true", true, "Saved.", declined),
        ("media_false", false, declined, "Saved."),
    ] {
        let session = &samples["key_session"][case];
        let mut rt = media_window("ask");
        pick(&mut rt, "apikey:openai");
        wait(&mut rt, "the switch showed", |rt| {
            rect_of(rt, add::MEDIA).is_some()
        });
        if on {
            tab_to_switch(&mut rt);
            text(&mut rt, " ");
        }
        press(&mut rt, "sign-ins-start-add");
        let mut expected = session["login.start"]["params"].clone();
        expected["id"] = json!("apikey:openai");
        assert_eq!(start_params(), expected, "{case}");
        reply(
            &mut rt,
            last_start(),
            session["login.start"]["reply"]["body"].clone(),
        );
        for reply in session["login.watch"]["replies"].as_array().unwrap() {
            if reply["frame"] == "StreamData" {
                event(&mut rt, reply["body"].clone());
            }
        }
        let id = session["login.watch"]["replies"][1]["body"]["id"]
            .as_str()
            .unwrap();
        refresh(
            &mut rt,
            json!({"result":{"rows":[scenes::connector(id,"OpenAI","ai_models","ok",Some("openai"),true)]}}),
        );
        wait(&mut rt, saved, |rt| drawn(rt, saved));
        assert!(!drawn(&rt, not_saved), "{case}");
        assert_eq!(writes(), [WriteKind::Start], "{case}");
    }
}

/// After CortexKit's service restarted, Alfonso opens itself again only once
/// the sign-in is over.
#[test]
fn a_sign_in_under_way_keeps_alfonso_open_after_a_restart() {
    use crate::module_health::recovery::restarted::tests::holds_until;
    let mut rt = window();
    press(&mut rt, &row_key(1, Section::AiModels, "test-account"));
    start_row(&mut rt, "test-account", "sign-in-again");
    assert!(crate::panes::sign_ins::under_way(&rt.state));
    holds_until(
        &mut rt,
        alfonso_core::app_update::Unfinished::SignIn,
        |rt| rt.update(|s, _| s.panes.sign_ins.vault = Default::default()),
    );
}

#[test]
fn a_sign_in_under_way_survives_dismissing_the_close_question() {
    let mut rt = window();
    press(&mut rt, &row_key(1, Section::AiModels, "test-account"));
    start_row(&mut rt, "test-account", "sign-in-again");
    rt.update(|s, tx| {
        assert_eq!(
            crate::placement::close_requested(s, tx),
            rune::CloseResponse::Defer
        );
    });
    crate::screen_tests::settle(&mut rt, 3);
    let line = alfonso_core::app_update::Unfinished::SignIn.words();
    assert!(drawn(&rt, line));
    rt.key(KeyEvent {
        key: Key::Command(','),
        mods: rune::Mods {
            cmd: true,
            ..rune::Mods::default()
        },
    });
    crate::screen_tests::settle(&mut rt, 3);
    let keep = rect_of(&rt, "close-keep-open").unwrap();
    click(&mut rt, keep);
    crate::screen_tests::settle(&mut rt, 3);
    assert!(!drawn(&rt, line));
    assert_eq!(rt.state.view_of(None::<&str>).template_name(), TITLE);
    assert!(sign_ins::under_way(&rt.state));
    assert_eq!(writes(), [WriteKind::Start]);
    assert!(rt.shell_request.is_none());
}
