//! The chat pane: an Alfonso's chat at one of four levels of detail, from
//! its messages alone to every call it made, or a read-only run transcript
//! that shows everything.
//!
//! What a chat holds, how it folds under the settings and which rows its
//! list has is decided in the crate `alfonso-chat` (`crates/chat/src/rows/`),
//! which any Alfonso app can use. Here those rows are drawn:
//!
//! - `rows.rs`: how many points of room stand above each row.
//! - `signs.rs`: the icon of each sign a row carries.
//! - `draw.rs`: each row drawn.
//! - `ring.rs`: keyboard stops in those rows, and their position in the viewport.
//! - `pane.rs`: the pane: a chat's state, its list, and the box the person
//!   writes in.
//! - `composer.rs`: chat bindings for the message box's fields and quotes.
//! - `going.rs`: going to a message of a chat, or to a control in it.
//! - `binding.rs`: what a Chat pane is bound to: where its level and width
//!   are kept, and what its owner adds to the pane's header.
//! - `chat_ref.rs`: which chat a message box writes to, an Alfonso's or a
//!   quick session's.
//! - `fallback.rs`: the model line while another model answers in place of
//!   the plan's, and the card that explains it.
//! - `shortcuts.rs`: the chat's commands on the platform's shortcut key,
//!   which also work in the message box, and the status bar's keys while
//!   the person types there.
//! - `moved_away.rs`: what stands in place of the message box while the
//!   Fonso lives on a computer whose chats can't be reached from here.
//! - `quick_deleted.rs`: the foot of a quick session's chat once the session
//!   is gone: a notice, and the person's words, locked.
//! - `sample.rs`: the built-in sample's chats, for the design sample.
//! - `live.rs`: a message still in the outbox as the chat's end shows it,
//!   and chat pages read from a folder.
//! - `reply_target.rs`: the ask a press on a reply to one opens.

mod approval;
pub(crate) mod arrival;
pub(crate) mod binding;
pub(crate) mod chat_ref;
pub mod composer;
pub mod draw;
pub(crate) mod fallback;
pub mod files;
pub(crate) mod going;
pub use alfonso_chat::chat_levels as levels;
pub use alfonso_chat::rows::{fold, items, tools};
pub(crate) mod detail;
pub mod live;
mod media_request;
pub(crate) mod moved_away;
pub(crate) mod moving;
pub(crate) mod needs_program;
pub(crate) mod origin;
pub mod pane;
pub(crate) mod pointer_typing;
pub(crate) mod quick;
pub(crate) mod quick_deleted;
mod reply_target;
pub(crate) mod ring;
pub mod rows;
pub mod sample;
pub(crate) mod say_media;
pub mod scenes;
#[cfg(test)]
pub(crate) mod served;
pub(crate) mod settings;
pub(crate) mod shortcuts;
pub(crate) mod signs;
pub(crate) mod slash;
mod speed;
pub mod subject;

#[cfg(test)]
mod working_tests;
