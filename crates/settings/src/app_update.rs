//! Restarting Alfonso into a version of it that waits, and what its last
//! installation came to. CortexKit's `ck` program does the work: `ck app
//! place-waiting` starts a helper of its own, which waits until Alfonso has
//! closed, puts the waiting version in place and, when asked, opens Alfonso
//! again. This holds the command's arguments, how its one-line answer is
//! read, what each answer lets the app do, and the words of the question
//! that comes first.
//!
//! The app closes on one answer alone, `started`: until the helper runs,
//! nothing would bring the person's windows back.

use std::time::Duration;

use serde::Deserialize;
use subc_control::UpdatesStatus;

/// How long the app waits for the command's answer.
pub const ANSWER_WAIT: Duration = Duration::from_secs(10);
/// The longest answer the app reads. A real one is a few hundred bytes.
pub const ANSWER_LIMIT: u64 = 64 * 1024;

/// The answer's own name and version.
const SCHEMA: &str = "ck.app.place/v1";
/// The one answer the app closes on.
pub(crate) const STARTED: &str = "started";
/// No version waits any more.
pub(crate) const NOTHING: &str = "nothing";
/// The version still waits and nothing is broken, as when another `ck` is
/// at work just now.
pub(crate) const WAITING: &str = "waiting";
/// The version couldn't be put in place, and the installed one is unchanged.
pub(crate) const FAILED: &str = "failed";
/// The installed system is too old for this version of Alfonso.
pub(crate) const APP_NEEDS_NEWER_SYSTEM: &str = "app_needs_newer_system";
/// The most characters of `ck`'s own words the app shows.
const SENTENCE_LIMIT: usize = 300;

/// The question's title, and its two buttons.
pub const TITLE: &str = "Restart Alfonso?";
pub const LATER: &str = "Later";
pub const RESTART: &str = "Restart";
/// The restart button while the command's answer is awaited.
pub const RESTARTING: &str = "Restarting\u{2026}";
/// The button that leaves an answer that didn't restart Alfonso.
pub const CLOSE: &str = "Close";
/// What the dialog says when no answer it can read came.
pub const DID_NOT_START: &str =
    "The restart didn\u{2019}t start. Try again, or quit Alfonso and open it again.";
/// The status bar's link beside "Updated to 0.1.1".
pub const WHATS_NEW: &str = "What\u{2019}s new";
/// The spoken label of the button that puts the status bar's line away.
pub const DISMISS: &str = "Dismiss";

/// The arguments that ask for the waiting version to be put in place once
/// Alfonso has closed. With `reopen` the helper then opens Alfonso again,
/// whatever came of it.
pub fn args(reopen: bool) -> Vec<String> {
    ["app", "place-waiting", "--wait"]
        .into_iter()
        .chain(reopen.then_some("--reopen"))
        .chain(["--json"])
        .map(str::to_owned)
        .collect()
}

/// The command's one line. Members it doesn't name are skipped.
#[derive(Deserialize)]
pub(crate) struct Line {
    schema: String,
    pub(crate) state: String,
    /// Null for the states that need none.
    #[serde(default)]
    pub(crate) reason: Option<String>,
    /// Null where no version waits.
    #[serde(default)]
    version: Option<String>,
    /// An answer without words is one the app has nothing to show of.
    #[serde(default)]
    sentence: Option<String>,
}

/// The command's answer, or none when it gave none in time, couldn't be
/// started or answered with something else.
pub(crate) fn read(line: Option<&[u8]>) -> Option<Line> {
    line.and_then(|bytes| serde_json::from_slice::<Line>(bytes).ok())
        .filter(|line| line.schema == SCHEMA)
}

/// What the dialog says in place of its question after an answer that
/// didn't restart Alfonso.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    pub sentence: String,
    /// Nothing is broken: the words are drawn as ordinary ones.
    pub calm: bool,
    /// Whether Restart is offered again.
    pub again: bool,
}

impl Said {
    fn did_not_start() -> Self {
        Self {
            sentence: DID_NOT_START.into(),
            calm: false,
            again: true,
        }
    }
}

/// What one answer lets the app do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum After {
    /// The helper runs: save the windows and quit.
    Quit,
    /// Close the dialog and ask for a fresh report: what it asked about no
    /// longer stands.
    Close,
    /// Stay open and say this.
    Say(Said),
}

/// What the answer to a press of Restart for `version` lets the app do.
/// `line` is the command's one line, none when it gave none in time or
/// couldn't be started. `waits` says whether the report still says that
/// this very version waits.
pub fn after(line: Option<&[u8]>, version: &str, waits: bool) -> After {
    let Some(line) = read(line) else {
        return After::Say(Said::did_not_start());
    };
    // A reason explains why nothing started, so an answer with one is not
    // `started`, whatever its state says.
    let plain = line.reason.is_none();
    let same = line.version.as_deref().is_none_or(|named| named == version);
    if line.state == STARTED && plain && same {
        return if waits { After::Quit } else { After::Close };
    }
    if line.state == NOTHING && plain {
        return After::Close;
    }
    let sentence = one_line(line.sentence.as_deref().unwrap_or_default());
    // The words of a `started` that isn't this press's say the app will
    // restart, which it won't.
    if sentence.is_empty() || line.state == STARTED {
        return After::Say(Said::did_not_start());
    }
    After::Say(Said {
        sentence,
        calm: line.state == WAITING,
        again: false,
    })
}

/// `words` as one line of at most 300 characters, with control characters
/// left out.
pub(crate) fn one_line(words: &str) -> String {
    let spaced: String = words
        .chars()
        .map(|c| {
            if c.is_whitespace() || matches!(c, '\u{2028}' | '\u{2029}') {
                ' '
            } else {
                c
            }
        })
        .filter(|c| !crate::visible_text::control(*c))
        .collect();
    let line = spaced.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= SENTENCE_LIMIT {
        return line;
    }
    let mut cut: String = line.chars().take(SENTENCE_LIMIT - 1).collect();
    cut.truncate(cut.trim_end().len());
    cut.push('\u{2026}');
    cut
}

/// Something of the person's that closing Alfonso would lose or cut off. What
/// they type to a Fonso or a room, in an answer or in a note on a document is
/// saved while they type and never counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Unfinished {
    Recording,
    Settings,
    /// Setup waits for an answer.
    Setup,
    /// Setup is at work. Its lines and questions go only to the Alfonso that
    /// started it.
    SetupRuns,
    SignIn,
    /// Files added to a message, an answer or a post that wasn't sent.
    Files,
    /// Words in the message box of one quick session, or of several, which
    /// aren't saved while they are typed.
    QuickMessage,
    QuickMessages,
    /// A form, from the moment it opens, whether anything was typed or not.
    Form,
    /// An update of this computer that this Alfonso started.
    Update,
}

impl Unfinished {
    pub fn words(self) -> &'static str {
        match self {
            Self::Recording => "Your voice recording isn\u{2019}t finished and would be lost.",
            Self::Settings => "Your changes in Settings aren\u{2019}t applied and would be lost.",
            Self::Setup => "Setup is waiting for your answer, which would be lost.",
            Self::SetupRuns => "Setup isn\u{2019}t finished.",
            Self::SignIn => "Your sign-in isn\u{2019}t finished and would be lost.",
            Self::Files => "The files you added but haven\u{2019}t sent would be lost.",
            Self::QuickMessage => {
                "Your message in a quick session isn\u{2019}t sent and would be lost."
            }
            Self::QuickMessages => {
                "Your messages in quick sessions aren\u{2019}t sent and would be lost."
            }
            Self::Form => "The form you have open isn\u{2019}t saved and would be lost.",
            Self::Update => "The update of this computer isn\u{2019}t finished.",
        }
    }

    /// Whether it changes this computer and must never be cut off, so the
    /// person isn't offered to do it either.
    pub fn at_work(self) -> bool {
        matches!(self, Self::SetupRuns | Self::Update)
    }
}

/// The question's text, a paragraph to a line. That everything typed is kept
/// is only said when nothing would be lost.
pub fn question(version: &str, unfinished: &[Unfinished]) -> Vec<String> {
    let mut lines = vec![format!(
        "Alfonso closes and opens again as version {version}. That takes about a minute."
    )];
    if unfinished.is_empty() {
        lines.push("Your Fonsos keep working, and everything you typed is kept.".into());
    } else {
        lines.push("Your Fonsos keep working.".into());
        lines.extend(unfinished.iter().map(|one| one.words().to_owned()));
    }
    lines
}

pub const CLOSE_TITLE: &str = "Close Alfonso?";
pub const KEEP_OPEN: &str = "Keep open";
pub const CLOSE_ANYWAY: &str = "Close anyway";

/// "Updated to 0.1.1", on the status bar after the first start of a newer
/// version.
pub fn updated(version: &str) -> String {
    format!("Updated to {version}")
}

/// What the last try to put a new version of Alfonso in place came to, as
/// far as the app has something to say about it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Placement {
    /// No try is known, it still waits as any version does, or it worked.
    #[default]
    None,
    /// It waits for a reason that Alfonso closing doesn't end, so only an
    /// update started by hand puts it in place.
    ByHand { version: String },
    Failed {
        version: String,
        /// Why, in words for a person.
        why: &'static str,
        /// The service's own code and message, for the log: the message is
        /// a technical cause.
        cause: String,
    },
}

/// What a failed installation came to, by the code the service gives. A
/// code the app doesn't know says only what holds for every failure.
fn why(code: &str) -> &'static str {
    match code {
        "download_changed" => "Its download was damaged and has been deleted.",
        "withdrawn" => "It\u{2019}s no longer offered.",
        "not_managed" => "This Alfonso wasn\u{2019}t installed by CortexKit\u{2019}s setup.",
        _ => "The version you have wasn\u{2019}t changed.",
    }
}

#[derive(Deserialize)]
struct LastPlacement {
    version: String,
    state: String,
    /// Why the version still waits. Absent or null when nothing is known.
    #[serde(default)]
    reason: Option<String>,
    /// Null unless the try failed.
    #[serde(default)]
    error: Option<PlacementError>,
}

/// A failure that doesn't say why still failed, so neither member has to
/// be there.
#[derive(Default, Deserialize)]
struct PlacementError {
    #[serde(default)]
    code: String,
    #[serde(default)]
    message: String,
}

/// The service's sentence for an `app_placement` that failed with
/// `app_needs_newer_system`. None for any other placement or without a sentence.
pub(crate) fn needs_newer_system_sentence(value: &serde_json::Value) -> Option<String> {
    let last: LastPlacement = serde_json::from_value(value.clone()).ok()?;
    if last.state != FAILED {
        return None;
    }
    let error = last.error?;
    if error.code != APP_NEEDS_NEWER_SYSTEM {
        return None;
    }
    let sentence = one_line(&error.message);
    (!sentence.is_empty()).then_some(sentence)
}

impl Placement {
    /// Read from `app_placement` in `updates.status`: `{version, sha256,
    /// state: waiting | placed | failed, reason, at_ms, error: {code,
    /// message} | null}`. The client library passes that member on unread,
    /// and a service from before placements sends null. This is the one
    /// place it is read.
    pub fn of(status: &UpdatesStatus) -> Self {
        let Some(last) = status
            .app_placement
            .as_ref()
            .and_then(|value| LastPlacement::deserialize(value).ok())
        else {
            return Self::None;
        };
        match last.state.as_str() {
            FAILED => {}
            // These end by themselves or once Alfonso has closed. Any other
            // reason may not, so no restart is promised for it.
            WAITING => {
                return match last.reason.as_deref() {
                    None | Some("app_running" | "busy" | "placing") => Self::None,
                    Some(_) => Self::ByHand {
                        version: one_line(&last.version),
                    },
                };
            }
            _ => return Self::None,
        }
        let error = last.error.unwrap_or_default();
        // Shown from `held` with the service's sentence among the software
        // left as it is; a failure row here would repeat it.
        if error.code == APP_NEEDS_NEWER_SYSTEM {
            return Self::None;
        }
        Self::Failed {
            version: one_line(&last.version),
            why: why(&error.code),
            cause: one_line(&format!("{}: {}", error.code, error.message)),
        }
    }
}

/// The version of Alfonso that is put in place once Alfonso has closed, as
/// [`waiting`] finds it, unless it waits for something else.
pub fn placed_at_quit(status: &UpdatesStatus) -> Option<Option<&str>> {
    let waiting = waiting(status)?;
    let by_hand = Placement::of(status);
    Some(waiting.filter(
        |version| !matches!(&by_hand, Placement::ByHand { version: held } if held == version),
    ))
}

/// The version of Alfonso the report says waits for it to close. A waiting
/// version stands on its own, so a report whose list of releases couldn't
/// be read still names it. The outer none is a report that says nothing
/// about Alfonso either way.
pub fn waiting(status: &UpdatesStatus) -> Option<Option<&str>> {
    let app = status.report.as_ref()?.app.as_ref()?;
    Some(
        app.staged
            .as_ref()
            .filter(|_| app.restart_needed)
            .map(|staged| staged.version.as_str()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn line(change: impl FnOnce(&mut Value)) -> Vec<u8> {
        let mut line = json!({
            "schema": "ck.app.place/v1", "state": "started", "version": "0.1.1",
            "reopened": false, "reason": null, "sentence": "Alfonso restarts in a moment."
        });
        change(&mut line);
        serde_json::to_vec(&line).unwrap()
    }

    fn read(change: impl FnOnce(&mut Value)) -> After {
        after(Some(&line(change)), "0.1.1", true)
    }

    #[test]
    fn the_command_waits_and_reopens_only_for_a_restart() {
        assert_eq!(
            args(true),
            ["app", "place-waiting", "--wait", "--reopen", "--json"]
        );
        assert_eq!(args(false), ["app", "place-waiting", "--wait", "--json"]);
    }

    /// Taking the check for `started` out of `after` makes this fail: every
    /// other state here comes without a reason and for the same version.
    #[test]
    fn only_started_quits() {
        assert_eq!(read(|_| {}), After::Quit);
        assert_eq!(
            read(|line| line["a_later_member"] = json!({"any": ["thing"]})),
            After::Quit,
            "members the app doesn't know are skipped"
        );
        for state in ["placed", WAITING, FAILED, "starting", "Started", ""] {
            let after = read(|line| line["state"] = json!(state));
            assert!(matches!(after, After::Say(_)), "{state:?}: {after:?}");
        }
        assert_eq!(read(|line| line["state"] = json!("nothing")), After::Close);
    }

    /// Every recorded answer, read for a press on the version it names. The
    /// sentences are the producer's to change, so each is compared only
    /// with its own file.
    #[test]
    fn each_recorded_answer_does_what_its_state_says() {
        for bytes in [
            fixture_bytes!("ck-app-place-v1/started.json").as_slice(),
            fixture_bytes!("ck-app-place-v1/nothing.json"),
            fixture_bytes!("ck-app-place-v1/placed.json"),
            fixture_bytes!("ck-app-place-v1/placed-reopened.json"),
            fixture_bytes!("ck-app-place-v1/waiting-app_running.json"),
            fixture_bytes!("ck-app-place-v1/waiting-busy.json"),
            fixture_bytes!("ck-app-place-v1/waiting-placing.json"),
            fixture_bytes!("ck-app-place-v1/failed-download_changed.json"),
            fixture_bytes!("ck-app-place-v1/failed-not_managed.json"),
            fixture_bytes!("ck-app-place-v1/failed-place_failed.json"),
            fixture_bytes!("ck-app-place-v1/failed-place_failed-reopened.json"),
            fixture_bytes!("ck-app-place-v1/failed-withdrawn.json"),
            fixture_bytes!("ck-app-place-v1/failed-app_needs_newer_system.json"),
        ] {
            let sample: Value = serde_json::from_slice(bytes).unwrap();
            let said = |calm| {
                After::Say(Said {
                    sentence: sample["sentence"].as_str().unwrap().into(),
                    calm,
                    again: false,
                })
            };
            let expected = match sample["state"].as_str().unwrap() {
                "started" => After::Quit,
                "nothing" => After::Close,
                "waiting" => said(true),
                _ => said(false),
            };
            assert_eq!(after(Some(bytes), "0.2.0", true), expected, "{sample}");
        }
        let started = fixture_bytes!("ck-app-place-v1/started.json");
        assert_eq!(
            after(Some(started), "0.1.9", true),
            After::Say(Said::did_not_start()),
            "another version"
        );
    }

    #[test]
    fn a_started_that_is_not_plainly_this_press_does_not_quit() {
        for change in [
            |line: &mut Value| line["reason"] = json!("app_running"),
            |line: &mut Value| line["reason"] = json!("a_later_reason"),
            |line: &mut Value| line["version"] = json!("0.1.2"),
            |line: &mut Value| line["schema"] = json!("ck.app.place/v2"),
            |line: &mut Value| line["state"] = json!(["started"]),
            |line: &mut Value| line["state"] = Value::Null,
        ] {
            assert_eq!(read(change), After::Say(Said::did_not_start()));
        }
        assert_eq!(
            after(Some(&line(|_| {})), "0.1.1", false),
            After::Close,
            "the report no longer says that this version waits"
        );
    }

    #[test]
    fn no_answer_or_one_that_cannot_be_read_offers_restart_again() {
        for bytes in [
            None,
            Some(b"".as_slice()),
            Some(b"started"),
            Some(b"{\"state\":\"started\"}"),
            Some(b"{\"schema\":\"ck.app.place/v1\",\"state\":\"started\""),
            Some(b"[]"),
            Some(b"\xff\xfe"),
        ] {
            assert_eq!(
                after(bytes, "0.1.1", true),
                After::Say(Said {
                    sentence: DID_NOT_START.into(),
                    calm: false,
                    again: true
                })
            );
        }
        let silent = read(|line| {
            line["state"] = json!("failed");
            line["sentence"] = Value::Null;
        });
        assert_eq!(silent, After::Say(Said::did_not_start()));
    }

    #[test]
    fn a_refusal_shows_cks_sentence_and_only_waiting_is_calm() {
        for (state, reason, calm) in [
            ("waiting", "busy", true),
            ("waiting", "placing", true),
            ("waiting", "a_later_reason", true),
            ("failed", "withdrawn", false),
            ("a_later_state", "a_later_reason", false),
            ("nothing", "a_later_reason", false),
        ] {
            let after = read(|line| {
                line["state"] = json!(state);
                line["reason"] = json!(reason);
                line["sentence"] = json!("Another update is running.");
            });
            assert_eq!(
                after,
                After::Say(Said {
                    sentence: "Another update is running.".into(),
                    calm,
                    again: false
                }),
                "{state} {reason}"
            );
        }
    }

    #[test]
    fn a_sentence_is_one_short_line_without_control_characters() {
        assert_eq!(
            one_line("  First\r\n\tsecond\u{1b}[31m \u{202e}third\u{2028}fourth\0 "),
            "First second[31m third fourth"
        );
        let long = one_line(&"\u{e9}".repeat(301));
        assert_eq!(long.chars().count(), 300);
        assert!(long.ends_with('\u{2026}'));
        assert_eq!(one_line(&"a".repeat(300)), "a".repeat(300));
        assert_eq!(one_line("\n\u{7}\t"), "");
    }

    #[test]
    fn the_question_names_each_thing_a_restart_would_lose() {
        assert_eq!(
            question("0.1.1", &[]),
            [
                "Alfonso closes and opens again as version 0.1.1. That takes about a minute.",
                "Your Fonsos keep working, and everything you typed is kept.",
            ]
        );
        assert_eq!(
            question("0.1.1", &[Unfinished::Recording, Unfinished::SignIn])[1..],
            [
                "Your Fonsos keep working.",
                "Your voice recording isn\u{2019}t finished and would be lost.",
                "Your sign-in isn\u{2019}t finished and would be lost.",
            ]
        );
        assert_eq!(
            question(
                "0.1.1",
                &[
                    Unfinished::SetupRuns,
                    Unfinished::Files,
                    Unfinished::QuickMessage,
                    Unfinished::QuickMessages,
                    Unfinished::Form,
                    Unfinished::Update,
                ]
            )[1..],
            [
                "Your Fonsos keep working.",
                "Setup isn\u{2019}t finished.",
                "The files you added but haven\u{2019}t sent would be lost.",
                "Your message in a quick session isn\u{2019}t sent and would be lost.",
                "Your messages in quick sessions aren\u{2019}t sent and would be lost.",
                "The form you have open isn\u{2019}t saved and would be lost.",
                "The update of this computer isn\u{2019}t finished.",
            ]
        );
    }

    fn placement(value: Value) -> Placement {
        let mut status = UpdatesStatus::new(None, false);
        status.app_placement = Some(value);
        Placement::of(&status)
    }

    #[test]
    fn only_a_failed_placement_is_said() {
        assert_eq!(
            Placement::of(&UpdatesStatus::new(None, false)),
            Placement::None
        );
        let failed = |error: Value| {
            placement(json!({
                "version": "0.1.1", "sha256": "ab", "state": "failed", "at_ms": 5,
                "error": error, "a_later_member": 1
            }))
        };
        for (code, why) in [
            (
                "place_failed",
                "The version you have wasn\u{2019}t changed.",
            ),
            (
                "a_later_code",
                "The version you have wasn\u{2019}t changed.",
            ),
            (
                "download_changed",
                "Its download was damaged and has been deleted.",
            ),
            ("withdrawn", "It\u{2019}s no longer offered."),
            (
                "not_managed",
                "This Alfonso wasn\u{2019}t installed by CortexKit\u{2019}s setup.",
            ),
        ] {
            assert_eq!(
                failed(json!({"code": code, "message": "rename:\npermission denied"})),
                Placement::Failed {
                    version: "0.1.1".into(),
                    why,
                    cause: format!("{code}: rename: permission denied"),
                }
            );
        }
        for error in [Value::Null, json!({"code": "place_failed"})] {
            assert!(matches!(
                failed(error),
                Placement::Failed { why, .. } if why == super::why("place_failed")
            ));
        }
        let Placement::Failed { cause, .. } =
            failed(json!({"code": "place_failed", "message": "a".repeat(900)}))
        else {
            panic!("it failed")
        };
        assert_eq!(cause.chars().count(), 300);
        assert_eq!(
            failed(json!({"code": APP_NEEDS_NEWER_SYSTEM, "message": "needs a newer Linux"})),
            Placement::None,
            "said from `held` with the service's sentence, not as a failed row"
        );
        for state in ["waiting", "placed", "a_later_state"] {
            assert_eq!(
                placement(json!({"version": "0.1.1", "state": state, "error": null})),
                Placement::None
            );
        }
        for unreadable in [Value::Null, json!([]), json!({"state": "failed"})] {
            assert_eq!(placement(unreadable), Placement::None);
        }
    }

    #[test]
    fn the_services_own_status_names_the_waiting_version_and_no_failure() {
        let status: UpdatesStatus =
            serde_json::from_slice(fixture_bytes!("updates-v1/daemon-app-waiting.json")).unwrap();
        assert_eq!(waiting(&status), Some(Some("1.2.3")));
        assert!(status.app_placement.is_some());
        assert_eq!(Placement::of(&status), Placement::None);
    }

    #[test]
    fn a_version_waits_only_when_the_report_says_both() {
        let mut report: subc_control::UpgradeCheckReport =
            serde_json::from_slice(fixture_bytes!("updates-v1/ck-index-stale.json")).unwrap();
        let status = |report| UpdatesStatus::new(Some(report), false);
        assert_eq!(waiting(&status(report.clone())), Some(None));
        let app = report.app.as_mut().unwrap();
        app.staged = Some(subc_control::UpgradeCheckStagedApp {
            version: "0.1.1".into(),
            sha256: "ab".into(),
            verified_at_ms: 1,
            extra: Default::default(),
        });
        assert_eq!(waiting(&status(report.clone())), Some(None));
        report.app.as_mut().unwrap().restart_needed = true;
        assert_eq!(
            waiting(&status(report.clone())),
            Some(Some("0.1.1")),
            "also while the list of releases can't be read"
        );
        report.app = None;
        assert_eq!(waiting(&status(report)), None);
        assert_eq!(waiting(&UpdatesStatus::new(None, true)), None);
    }
}
