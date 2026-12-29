# Architecture

Alfonso Desktop shows your Fonsos, the AI partners you work with over time: what each is doing, what needs your attention, and their chats, rooms, boards, delegated work and context. It runs on macOS, Windows and Linux.

The app owns no agent state. Every fact it shows is a reply from a module of the CortexKit daemon on this computer, and every change the person makes is an operation sent to a module. So the app is a client of those modules, a model of what they last said, and views that draw that model.

This document holds only what is true for the whole app. `STRUCTURE.md` is the directory map, and the details of each part are in `docs/`, listed at the end.

## Terms

- **Fonso:** a long-lived AI partner with its own sessions, board, asks and creature. The code still says Alfonso. The **fleet** is all of them.
- **Module:** a part of the daemon, routed by id: `prefrontal` (fleet, boards, asks, rooms, delegated work, artifacts), `occipital` (chats), `entorhinal` (identities, and which runner holds a session), `magic-context` (context), `astrocyte` (model steps and usage), `cingulate` (approvals and permissions), `callosum` (computers and pairing), `claustrum` (sign-ins and keys).
- **Op:** one operation the app sends. The closed `Op` enum in `crates/wire/src/wire/mod.rs` is the app's whole daemon surface.
- **Read, watch:** one request and reply; a stream of changes until it ends.
- **Source:** code in `src/source/` that runs a module's calls and hands the answers to the window's thread.
- **State, model:** `App` in `src/state.rs`, the one struct the window draws; and what the fleet-level panes draw from, built by core's `live` module.
- **View, group, pane, place:** a saved tree of splits in a tab of the title bar; a region of it about one Fonso; one component in it; a screen about no one Fonso, listed in the rail.
- **Input gate:** the rules in `crates/wire/src/gate.rs` that every write passes before it is sent.
- **Scene:** a named state of the window from sample data, drawn without a window or daemon for tests and pictures.
- **Sample set:** a partner's tagged recordings, pinned in `fixtures/` and decoded by tests.

## The layers

Rules are plain Rust that is tested without a window; the app holds the sources and the views. Each crate uses only those before it:

1. `alfonso-chat`: the rules of a chat. No connection, no waiting, no files.
2. `alfonso-wire`: the daemon connection, what every reply means, and when to read again. It knows no pages.
3. `alfonso-analytics`, `alfonso-settings`, `alfonso-catalog`: the page rules of those areas.
4. `alfonso-core`: what every other page shows: its form for a size, rows, words and keys. No UI.
5. The app in `src/`: sources, state, and views drawn with Rune.

Programs beside the app do what must not run inside it: reading PDFs, showing a Fonso's HTML page, connecting to the Linux desktop's bus, and opening the app through the daemon on Windows and Linux.

## The connection

The app has one connection, over `subc-client-rs`, and finds the daemon only through this user's own connection file, never through an environment variable. The client brings it back after a drop. It runs on a small tokio runtime; answers cross to the window's thread through a channel. Each new connection first asks whether Subconscious recognises this copy; a copy that no module would answer shows a page that says so. One copy of the app runs at a time for each person.

## From a reply to the screen

1. **A source reads or watches.** Fleet-wide feeds always run. Reads about one Fonso or one place run only for what a window shows, and again when a watch says that it changed.
2. **The rules say what the reply means.** Lists are read row by row, so one unreadable row is left out and logged while the rest show. A failed read keeps the last good value. A member that wasn't sent is not a member that is empty.
3. **The window takes the answers** at the start of its next frame. A value is written only when it differs from the one held.
4. **Only what changed is built again.** The rail, the bars and each pane are kept between frames; a long list builds only the rows in or near sight.

Subscribing succeeds before the module has looked at the request, so a refusal arrives only as how the stream ended. Every watch loop checks that (`ended` in `crates/wire/src/wire/mod.rs`). A read that failed is asked for again after a pause that grows (`AskAgain`), never at the next poll, because everything that arrives runs the polls again.

Chats come as one finished list from Chat Views, for Fonsos, quick sessions, workers and runs alike. The app joins no streams of its own.

## Writes

Everything that changes something outside the app passes the input gate:

- Only a real press on the control itself counts: no click that merely brought the window forward, no second click of a double click, no repeating key. The window must have been active and unmoved for 500 ms.
- A press authorises exactly the operation shown, once, within 10 seconds. What changed since it was drawn sends nothing.
- A press through the accessibility interface may come from another program, so it counts only after the person confirmed exactly that operation to the computer. `crates/wire/src/gate/unasked.rs` lists the few exceptions, each with its reason.
- A few steps that the app takes by itself, such as opening again after the daemon restarted, pass no gate. `docs/writes.md` names them.
- The app sends no write again by itself, except where the module takes it at most once under its first id, or where the first try certainly took nothing. A write the person tries again keeps its id.
- An answer that was lost is read back, never guessed.
- A window that a script drives, or that is drawn without a window, is look-only: it sends nothing and saves nothing.

What one press authorises on each control, and each case that goes again by itself, is in `docs/writes.md`. Read its entry before you change such a control, and add one for a new control.

## Windows

`App` holds the daemon's data, the pages, drafts and settings once for all windows. `WindowState` holds what one window shows: its page, dialogs, cursors, scroll positions, input gate. A draw reads `InWindow`, the app and the one window it draws. A press in one window never lets through what another shows, and a dialog that acts on one thing is open in one window at most.

Views are data (`crates/core/src/views/`). The arrow keys use pane positions from that tree, not from the screen. Single-letter commands require pane focus. After a click in a Chat or Room pane, letters go to its message box. Use a navigation key to get the pane commands again.

## Rune

The window is drawn with the Rune UI framework, from CortexKit's fork (`github.com/cortexkit/rune`, branch `cortexkit`). Every Rune entry in `Cargo.toml` names the same commit. Where Rune is wrong for the app, the fork is changed and the fault reported upstream, not worked around here.

## Rules that keep the app correct

1. The app shows only what modules said, and says why when they didn't. No guessed values, and no sample data in live panes.
2. Every daemon operation is an `Op`; there is no call by a string.
3. Rules live in the crates and are tested without a window.
4. A watch loop checks how its stream ended.
5. Every write passes the input gate, and none goes again by itself but for the cases in `docs/writes.md`.
6. Partners' sample sets are pinned byte for byte at their tag and checked against its `SHA256SUMS`.
7. Wire types set defaults per field with a reason, never on a whole struct, so a renamed field fails loudly.
8. Everything works from the keyboard alone on macOS, Windows and Linux.
9. A test that guards a fix fails with the fix undone (`script/red`).
10. A window test waits for the state it expects, never for "no work running".

## Details

| Document | What is in it |
|---|---|
| `docs/writes.md` | Every control that changes something: what its press authorises, and what happens when the answer is lost |
| `docs/connection.md` | Recognition of this copy, reconnecting, watches, file transfers, reads that failed |
| `docs/chats.md` | How a chat is read, kept and drawn; the pictures of chats and questions |
| `docs/pages.md` | A Fonso's details, the first page, several windows, the rail's list, Runs |
| `docs/systems.md` | Alfonso Setup, the icon, what Linux needs, HTML pages, PDF previews |
| `docs/where.md` | The files of each feature, the tests by area, the saved files |

This document and `STRUCTURE.md` stay short, because every agent that works here carries them in each request (`script/file-sizes` checks it). A detail of one part belongs in the comment beside its code, or in the document for its area.
