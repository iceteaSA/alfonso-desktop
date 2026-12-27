use std::rc::Rc;

use cortexkit_agent_identity::{FleetAgentIdentity, FleetAgentRole};

use crate::ui::action::{self, Size, Weight};
use alfonso_core::{panes::projects::Tree, wire::projects::ApprovalState};
use rune::{Color, Cursor, El, GrowthSpec, ScrollSpec, TextStyle, col, row, text};

use crate::{
    icons,
    shown::Shown,
    ui::{MEDIUM, REGULAR, SEMIBOLD, avatar, icon},
};

use super::*;
use crate::state::{InWindow, Which};
use crate::ui::scale::{
    GROUP_BELOW, META, RADIUS_CARD, RADIUS_PANEL, S4, S6, S8, S10, S12, S16, S24, TEXT,
};

const WARNING: &str = "No Fonso can start in this folder until you approve it. Approve a folder only if you trust what is in it: a Fonso there can read and change its files.";

/// About how tall a folder's row stands on a project's page, with the
/// computer it is on above its path, for a list long enough to build only
/// the rows in sight.
const FOLDER_ROW: f32 = 56.;

pub(super) fn pane(s: &InWindow, pane: u64) -> Drawn {
    let Some(listing) = s.data.projects.registry.as_ref() else {
        return super::super::notice(
            s,
            pane,
            Component::Projects,
            if s.data.projects.failed {
                rules::LIST_UNREAD
            } else {
                "Reading projects and workspaces…"
            },
        );
    };
    let narrow = narrow(s, s.id(), pane);
    // The form shows only in the pane and window it was opened from.
    let form = s.panes.projects.form_in(s.id(), pane);
    let editing = form.is_some();
    let range = selection(s, s.id());
    let open = editing || (s.window().panes.projects.opened && range.is_some());
    // A Bring files review stands in place of its project's page, with its
    // own way back.
    let reviewing = !editing && bring::shown(s, s.id(), pane).is_some();
    let mut body = row()
        .w_full()
        .grow(1.)
        .min_h(0.)
        .min_w(0.)
        .px(card_rules::PAD)
        .pt(S10)
        .gap(card_rules::SIDE_GAP);
    if !narrow || !open {
        body = body.child(cards::column(s, pane, listing));
    }
    if !narrow || open {
        let part = if let Some(form) = form {
            forms::draw(s, pane, form)
        } else {
            match range {
                Some(Selection::Workspace(group)) => workspace(s, pane, &group),
                Some(Selection::Unplaced(group)) => super::changes::unplaced(s, pane, &group),
                Some(Selection::Project { row, workspace }) => project(s, pane, row, workspace),
                // Nothing is picked when the place first opens. An empty
                // side would read as a fault, so it says what to do, in the
                // words Flows and Runs use.
                None => col().child(line(rules::PICK_ONE, 13., REGULAR, s.palette.ink_3)),
            }
        };
        let p = &s.palette;
        let content = col()
            .w_full()
            .min_w(0.)
            .px(S24)
            .py(S24)
            .gap(20.)
            .children(
                (narrow && !editing && !reviewing)
                    .then(|| button(s, pane, "Back", Action::Back, Tone::Quiet, true)),
            )
            .child(part);
        // The picked project stands on a card of its own beside the cards,
        // as tall as what it shows; past the pane's height it scrolls.
        let sheet = col()
            .w_full()
            .min_w(0.)
            .radius(RADIUS_PANEL)
            .fill(p.sheet)
            .border(1., p.rule)
            .border_layout()
            .child(content);
        let side = col()
            .key(DETAIL)
            .min_w(0.)
            .min_h(0.)
            .scroll(ScrollSpec::default())
            .child(col().w_full().min_w(0.).pb(card_rules::PAD).child(sheet));
        body = body.child(if narrow {
            side.grow(1.)
        } else {
            side.w(card_rules::SIDE_WIDTH)
        });
    }
    Drawn {
        body: match super::paired::made_line(s, pane) {
            // What a paired computer made from a form stands above the
            // cards and the detail, outside either's scroll.
            Some(made) => col()
                .w_full()
                .grow(1.)
                .min_h(0.)
                .min_w(0.)
                .child(made)
                .child(body),
            None => body,
        },
        count: None,
        bare: false,
        trailing: None,
        // The cards and the side stand on the pane's ground, a step darker
        // than their own white.
        recessed: true,
        column: None,
    }
}

pub(super) fn line(words: impl Into<String>, size: f32, weight: f32, color: Color) -> El {
    text(words.into())
        .font(TextStyle::new(size, weight).lh(size * super::super::LINE_HEIGHT))
        .color(color)
}

pub(super) fn number(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

pub(super) fn heading(s: &App, title: &str, sub: Option<&str>, action: Option<El>) -> El {
    row()
        .key("projects-head")
        .w_full()
        .min_w(0.)
        .gap(S12)
        .child(
            col()
                .grow(1.)
                .min_w(0.)
                .shrink()
                .child(
                    line(title, 17., SEMIBOLD, s.palette.ink)
                        .truncate()
                        .min_w(0.),
                )
                .children(sub.map(|sub| {
                    line(sub, 12., REGULAR, s.palette.ink_3)
                        .truncate()
                        .min_w(0.)
                })),
        )
        .children(action)
}

pub(super) fn caption(s: &App, words: &str, count: Option<usize>) -> El {
    row()
        .gap(S8)
        .center_y()
        .pb(3.)
        .child(line(words.to_uppercase(), 10.5, SEMIBOLD, s.palette.ink_3))
        .children(count.map(|count| line(count.to_string(), 10.5, REGULAR, s.palette.ink_3)))
}

/// A caption over a list of rows: it keeps clear of the first row, whose
/// hovered or picked fill would otherwise run up to its words.
pub(super) fn list_caption(s: &App, words: &str, count: Option<usize>) -> El {
    caption(s, words, count).pb(GROUP_BELOW)
}

#[derive(Clone, Copy)]
pub(super) enum Tone {
    Quiet,
    Plain,
    Strong,
}

impl Tone {
    pub(super) fn weight(self) -> Weight {
        match self {
            Self::Strong => Weight::Primary,
            Self::Plain | Self::Quiet => Weight::Plain,
        }
    }
}

pub(super) fn button(
    s: &InWindow,
    pane: u64,
    words: &str,
    action: Action,
    tone: Tone,
    enabled: bool,
) -> El {
    let id = action.id();
    button_keyed(s, pane, words, action, tone, enabled, id)
}

/// A button for `action` under the key `id`, for an action drawn in more
/// than one place at once, such as a workspace's "Add a project…" on its
/// heading and on its page.
pub(super) fn button_keyed(
    s: &InWindow,
    pane: u64,
    words: &str,
    action: Action,
    tone: Tone,
    enabled: bool,
    id: String,
) -> El {
    let window = s.id();
    let size = match action {
        Action::CancelForm
        | Action::SubmitForm(_)
        | Action::CancelRename
        | Action::SubmitRename
        | Action::FolderReviewCancel
        | Action::FolderReviewUse(_)
        | Action::KindConfirm(_)
        | Action::KindCancel
        | Action::PackConfirm(_)
        | Action::PackCancel
        | Action::PackUse(_)
        | Action::PackUseDefault
        | Action::PackPickerCancel => Size::Form,
        _ => Size::Compact,
    };
    let menu = matches!(
        action,
        Action::DomainMenu { .. }
            | Action::FolderMenu(_)
            | Action::PeerFolderMenu { .. }
            | Action::ComputerMenu
    );
    let open = menu
        && s.windows
            .get(window)
            .menu
            .as_ref()
            .is_some_and(|menu| menu.anchored_to(&id));
    let button = action::button(&s.palette, words, tone.weight(), size, enabled).key(id);
    let button = if enabled {
        crate::ui::pressable(button, move |s, tx| {
            actions::activate(s, action.clone(), pane, tx)
        })
    } else {
        button
    };
    if menu {
        crate::menu::trigger(button, open)
    } else {
        button
    }
}

fn detail_line(s: &App, key: &str, label: &str, value: Option<El>, actions: Vec<El>) -> El {
    row()
        .key(format!("projects-fact:{key}"))
        .w_full()
        .min_w(0.)
        .center_y()
        .gap(S12)
        .py(S6)
        .child(
            line(label, 12., REGULAR, s.palette.ink_3)
                .w(96.)
                .min_w(96.)
                // A computer's name can be longer than the column.
                .truncate(),
        )
        .child(col().grow(1.).min_w(0.).shrink().children(value))
        .children(actions)
}

fn workspace(s: &InWindow, pane: u64, group: &GroupRows<'_>) -> El {
    let workspace = group
        .group
        .workspace
        .expect("a workspace detail is a workspace");
    let p = &s.palette;
    let fleet = &s.data.fleet;
    let total = (fleet.read && group.count.is_some()).then(|| {
        group
            .projects
            .iter()
            .filter_map(|row| rules::tree(fleet, row.project))
            .map(|tree| tree.head.iter().count() + tree.hired.len())
            .sum::<usize>()
    });
    let sub = summary([
        group.count.map(|n| number(n, "project", "projects")),
        total.map(|n| number(n, "Fonso", "Fonsos")),
    ]);
    let id = workspace
        .workspace_id
        .as_deref()
        .filter(|id| !id.is_empty());
    let open = id.map(|id| {
        let add = button(
            s,
            pane,
            "Add a project…",
            Action::AddProject {
                workspace: id.into(),
                name: workspace.name.clone(),
            },
            Tone::Plain,
            s.panes.projects.sending.is_none(),
        );
        row()
            .center_y()
            .gap(S8)
            .child(add)
            .child(super::changes::more_button(
                s,
                pane,
                Action::WorkspaceMore(id.into()),
            ))
    });
    // A folder just sent shows in the row until the list read after it has
    // come back.
    let sent = s
        .panes
        .projects
        .folder_sent
        .as_ref()
        .filter(|(space, _)| Some(space.as_str()) == id);
    let folders = match sent {
        Some((_, folder)) => Some(
            col()
                .min_w(0.)
                .child(path_line(s, folder.as_deref().unwrap_or("None"))),
        ),
        None => workspace.root.as_ref().map(|root| {
            col()
                .min_w(0.)
                .child(path_line(s, root.as_deref().unwrap_or("None")))
                .children(
                    workspace
                        .approval
                        .as_ref()
                        .and_then(|approval| approval_words(approval.state))
                        .map(|words| line(words, 11., REGULAR, p.ink_3)),
                )
        }),
    };
    let known = super::computers::Known::new(s);
    let controls = id
        .filter(|_| !s.panes.projects.prompted_write_pending())
        .map(|id| {
            button(
                s,
                pane,
                "Change…",
                Action::FolderMenu(id.into()),
                Tone::Plain,
                true,
            )
            .label(format!("Change folder, {}", known.here_short()))
        })
        .into_iter()
        .collect();
    let peers = id.map_or_else(Vec::new, |id| known.workspace_rows(s, id));
    // The folder on each computer, this one's first, under the computer's
    // name.
    let facts = col()
        .w_full()
        .min_w(0.)
        .child(list_caption(s, "Folders", None))
        .child(detail_line(
            s,
            "folder",
            known.here_short(),
            folders,
            controls,
        ))
        .children(id.and_then(|id| feedback(s, pane, &Target::WorkspaceFolder(id.into()))))
        .children(
            peers
                .iter()
                .map(|peer| super::paired_folders::peer(s, pane, id.unwrap_or_default(), peer)),
        );
    let projects = col()
        .key("projects-projects")
        .w_full()
        .min_w(0.)
        .child(list_caption(s, "Projects", group.count))
        .child(project_list(s, pane, group));
    col()
        .w_full()
        .min_w(0.)
        .gap(S16)
        .child(heading(s, &workspace.name, sub.as_deref(), open))
        .child(facts)
        .children(super::heads::section(s, pane, workspace))
        .children(group.count.map(|_| projects))
}

/// A group's projects, one row each with who works in it, on a workspace's
/// page or the page of the projects in no workspace. The list runs on down
/// the page and scrolls with it; a box of its own would show a dozen
/// projects with empty page under them.
pub(super) fn project_list(s: &InWindow, pane: u64, group: &GroupRows<'_>) -> El {
    let fleet = &s.data.fleet;
    let count = group.projects.len();
    let known = super::computers::Known::new(s);
    let entries: Rc<Vec<_>> = Rc::new(
        group
            .projects
            .iter()
            .map(|row| {
                let members = rules::tree(fleet, row.project);
                // The head can run elsewhere. Don't infer its computer
                // from the workspace folder when its location is unknown.
                let head = members.as_ref().and_then(|tree| tree.head).map(|head| {
                    match known.head(s, &head.agent_id) {
                        Some(computer) => format!("Head: {} · {computer}", head.display_name),
                        None => format!("Head: {}", head.display_name),
                    }
                });
                // Only a fleet read that found nobody says so; before it
                // has answered, the row says nothing of who works there.
                let nobody = members
                    .as_ref()
                    .is_some_and(|tree| tree.head.is_none() && tree.hired.is_empty());
                let hired = members
                    .filter(|tree| !tree.hired.is_empty())
                    .map(|tree| format!("{} hired", tree.hired.len()));
                (
                    row.key(),
                    row.project.name.clone(),
                    if nobody {
                        Some(rules::NO_ALFONSO.to_owned())
                    } else {
                        summary([head, hired])
                    },
                    row.unapproved(),
                )
            })
            .collect(),
    );
    let rows = Rc::clone(&entries);
    col()
        .key("projects-workspace-projects")
        .w_full()
        .min_w(0.)
        .child(col().w_full().growth(GrowthSpec::default()).virtual_rows(
            count,
            36.,
            move |_: &App, i| format!("workspace-project-slot-{}", row_key(&rows[i].0)).into(),
            move |s: &App, i| {
                let (pick, name, sub, unapproved) = &entries[i];
                let pick = pick.clone();
                let p = &s.palette;
                let control = row()
                    .key(format!("projects-row:{i}"))
                    .role("button")
                    .label(format!("Show project {name}"))
                    .focusable(true)
                    .w_full()
                    .min_w(0.)
                    .center_y()
                    .gap(S10)
                    .h(36.)
                    .radius(4.)
                    .hover_fill(p.sheet_2)
                    .child(icon(&icons::FOLDER, 16., p.ink_3).a11y_hidden())
                    .child(
                        line(name, 13., REGULAR, p.ink)
                            .min_w(0.)
                            .shrink()
                            .truncate(),
                    )
                    .children(sub.as_ref().map(|sub| {
                        line(sub, 12., REGULAR, p.ink_3)
                            .min_w(0.)
                            .shrink()
                            .truncate()
                    }))
                    .children(
                        (*unapproved != 0)
                            .then(|| line("Not approved", 12., REGULAR, p.page_warning)),
                    )
                    .on_press(move |s: &mut App, tx: &mut Tx| {
                        show_pick(s, pick.clone(), true, pane, tx)
                    });
                // A virtual list puts its own key on each row it builds, in
                // place of the row's. The button keeps its key one level
                // down, so Tab can reach it.
                col().w_full().child(control)
            },
        ))
}

fn project(s: &InWindow, pane: u64, row: ProjectRow<'_>, workspace: Option<&str>) -> El {
    if let Some(view) = bring::view(s, s.id(), pane) {
        return bring::draw(s, pane, &view);
    }
    let window = s.id();
    let project = row.project;
    let id = project.id();
    let folders = rules::folders(project);
    let facts = &s.data.projects.facts;
    let known = super::computers::Known::new(s);
    let peers = id.map_or_else(Vec::new, |id| known.project_rows(s, id));
    let paired_folders: usize = peers
        .iter()
        .map(|peer| match &peer.row {
            super::computers::Row::Folders { folders, .. } => folders.len(),
            _ => 0,
        })
        .sum();
    // How many computers hold its folders, said only when every source
    // agrees on more than one; it then stands for the count of folders.
    let computers = alfonso_core::panes::projects::placement::computers_in_detail(
        id.and_then(|id| known.count(s, id)),
    );
    // A project made with no folder says so where the folders would be
    // counted and listed; only the list's mark says which project that is.
    let without_folder = project.without_folder();
    let local_folders = project.roots.is_some() || project.root_records.is_some();
    let sub = summary([
        workspace.map(|name| format!("In {name}")),
        if without_folder {
            Some(rules::no_folder::NO_FOLDER.into())
        } else if computers.is_some() {
            computers
        } else {
            local_folders.then(|| number(folders.len(), "folder", "folders"))
        },
    ]);
    let p = &s.palette;
    // The name gives way to the rename field where it was opened; elsewhere
    // the name stands with the More button beside it.
    let renaming = s
        .panes
        .projects
        .renaming_in(window, pane)
        .filter(|renaming| Some(renaming.project.as_str()) == id);
    let head = match renaming {
        Some(renaming) => super::changes::rename_field(s, pane, renaming, sub.as_deref()),
        None => heading(
            s,
            &project.name,
            sub.as_deref(),
            id.map(|id| super::changes::more_button(s, pane, Action::More(id.into()))),
        ),
    };
    let mut body = col()
        .w_full()
        .min_w(0.)
        .gap(S16)
        .child(head)
        .children(id.and_then(|id| feedback(s, pane, &Target::Move(id.into()))))
        .children((row.unapproved() != 0 || peers.iter().any(paired_approval::needs_approval)).then(|| {
            col()
                .key("projects-warning")
                .w_full()
                .min_w(0.)
                .px(S12)
                .py(S8)
                .radius(8.)
                .fill(p.ask_wash)
                .border(1., p.ask_rule)
                .border_layout()
                .child(line(if row.unapproved() != 0 { WARNING } else { "Approve only folders you trust. Fonsos can read and change the files in an approved folder." }, 12., REGULAR, p.ink).wrap_anywhere())
        }));
    if without_folder {
        body = body.child(super::no_folder::page(s));
    } else if local_folders || !peers.is_empty() {
        let count = folders.len();
        // Each folder names the computer it is on, this one's first.
        let here = known.here().to_owned();
        let rows = if count > 12 {
            let id = id.map(str::to_owned);
            let entries: Vec<_> = folders
                .iter()
                .map(|folder| (folder.path.to_owned(), folder.record.cloned()))
                .collect();
            detail_rows(
                s,
                "projects-folder-scroll",
                entries,
                FOLDER_ROW,
                |(path, _)| path.clone(),
                move |s, index, (path, record)| {
                    // Rune builds the rows in sight later, handing each the app.
                    let s = &InWindow::new(s, window);
                    project_folder(
                        s,
                        pane,
                        id.as_deref(),
                        index,
                        &rules::Folder {
                            path,
                            record: record.as_ref(),
                        },
                        &here,
                    )
                },
            )
        } else {
            col().w_full().min_w(0.).children(
                folders
                    .iter()
                    .enumerate()
                    .map(|(index, folder)| project_folder(s, pane, id, index, folder, &here)),
            )
        };
        let total = Some(count + paired_folders);
        // "Bring files…" stands at the caption's end where the project has
        // folders to bring files between.
        let head = match id.and_then(|id| bring::entry_button(s, pane, id)) {
            Some(entry) => rune::row()
                .w_full()
                .min_w(0.)
                .gap(S12)
                .center_y()
                .pb(S6)
                .child(caption(s, "Folders", total).grow(1.).min_w(0.))
                .child(entry),
            None => list_caption(s, "Folders", total),
        };
        body = body.child(
            col()
                .w_full()
                .min_w(0.)
                .child(head)
                .child(rows)
                .children(
                    peers
                        .iter()
                        .map(|peer| super::computers::project_peer(s, pane, id, peer)),
                )
                .children(id.and_then(|id| bring::saved(s, pane, id))),
        );
    }
    if let Some(id) = id {
        body = body.children(github_connection(s, project).map(|offer| {
            let main = rune::row()
                .w_full()
                .min_w(0.)
                .center_y()
                .gap(S8)
                .child(
                    text(offer.line)
                        .font(TEXT)
                        .color(p.ink_3)
                        .min_w(0.)
                        .grow(1.)
                        .shrink()
                        .wrap_anywhere(),
                )
                .children(offer.button.map(|action| {
                    button(
                        s,
                        pane,
                        action.label(),
                        Action::GithubConnection(action),
                        Tone::Plain,
                        true,
                    )
                }));
            match offer.quiet {
                Some(quiet) => col().w_full().min_w(0.).gap(S4).child(main).child(
                    text(quiet)
                        .font(META)
                        .color(p.ink_3)
                        .min_w(0.)
                        .wrap_anywhere(),
                ),
                None => main,
            }
        }));
        let domain = facts.domains.get(id).map(|held| {
            // The review of a kind change stands under the row in place of
            // its button, as the pack question does under the pack row.
            let review = super::kind::shown_in(s, window, pane, id);
            let change = Action::DomainMenu {
                project: id.into(),
                present: held.clone(),
            };
            let choices = if review.is_some() {
                Vec::new()
            } else {
                vec![
                    button(
                        s,
                        pane,
                        "Change…",
                        change,
                        Tone::Plain,
                        s.panes.projects.sending.is_none(),
                    )
                    .label("Change Kind"),
                ]
            };
            let value = held.as_deref().map_or_else(
                || "Not set".into(),
                |domain| rules::kind_title(domain, super::kinds(s)),
            );
            col()
                .w_full()
                .min_w(0.)
                .child(detail_line(
                    s,
                    "domain",
                    "Kind",
                    Some(line(value, 12., REGULAR, p.ink).min_w(0.).truncate()),
                    choices,
                ))
                .children(review.map(|review| super::kind::card(s, pane, review)))
                .children(feedback(s, pane, &Target::Domain(id.into())))
        });
        let pack = pack(s, pane, id);
        if domain.is_some() || pack.is_some() {
            body = body.child(col().w_full().min_w(0.).children(domain).children(pack));
        }
    }
    if let Some(tree) = rules::tree(&s.data.fleet, project) {
        body = body.child(agents(s, pane, tree, id, &known));
    }
    body
}

fn github_connection(
    s: &App,
    project: &alfonso_core::wire::projects::Project,
) -> Option<alfonso_core::sign_ins::connect_github::ProjectLine> {
    use alfonso_core::sign_ins::connect_github;
    use alfonso_core::wire::connections::coverage::{Coverage, Reason};

    let held = &s.data.github_connection;
    if held.coverage.is_empty() {
        return None;
    }
    let coverage = held.coverage.get(&super::repository_of(s, project)?)?;
    let list = s.data.projects.registry.as_ref();
    let others: Vec<&str> = match coverage {
        Coverage::NotCovered(Reason::SeveralProjects(all)) => all
            .iter()
            .filter(|id| Some(id.as_str()) != project.id())
            .filter_map(|id| Some(list?.project(id)?.name.as_str()))
            .collect(),
        _ => Vec::new(),
    };
    let key = s
        .panes
        .sign_ins
        .vault
        .rows()
        .is_some_and(|rows| rows.iter().any(connect_github::is_github_key));
    held.state.project(connect_github::About {
        coverage,
        key,
        others: &others,
    })
}

/// The memory pack row, with the pack picker or the question under it
/// while one is open.
fn pack(s: &InWindow, pane: u64, id: &str) -> Option<El> {
    let p = &s.palette;
    let facts = &s.data.projects.facts;
    let read = facts.packs.get(id)?;
    let kind = facts.domains.get(id).map(Option::as_deref);
    let domain_words =
        kind.map(|held| held.map(|domain| rules::kind_title(domain, super::kinds(s))));
    let domain = domain_words.as_ref().map(|held| held.as_deref());
    let words = rules::pack_row(read, facts.defaults.get(id), domain)?;
    // A question asked from another pane or window leaves this row as it
    // was; only where it was asked does it stand under the row.
    let question = s
        .panes
        .projects
        .pack_question_in(s.id(), pane)
        .filter(|question| question.project == id);
    let picker = s
        .panes
        .projects
        .pack_picker_in(s.id(), pane)
        .filter(|picker| picker.project == id);
    let enabled = s.panes.projects.sending.is_none();
    // A project of a known kind changes its pack in the picker of that
    // kind's packs; one with no kind keeps the row's one change.
    let actions = match (kind, question.is_some() || picker.is_some()) {
        (_, true) => Vec::new(),
        (Some(Some(domain)), false) => vec![
            button(
                s,
                pane,
                "Change…",
                Action::PackPicker {
                    project: id.into(),
                    domain: domain.into(),
                },
                Tone::Plain,
                enabled,
            )
            .label("Change Memory pack"),
        ],
        _ => rules::pack_offer(read, super::packs::back_to(s, id))
            .map(|offer| offer_button(s, pane, id, offer, enabled))
            .into_iter()
            .collect(),
    };
    let value = col()
        .min_w(0.)
        .child(line(words.title, 12., REGULAR, p.ink).min_w(0.).truncate())
        .child(line(words.sub, 11., REGULAR, p.ink_3).min_w(0.).truncate());
    Some(
        col()
            .w_full()
            .min_w(0.)
            .child(detail_line(s, "pack", "Memory pack", Some(value), actions))
            .children(picker.map(|picker| super::packs::picker(s, pane, picker)))
            .children(question.map(|question| pack_question(s, pane, question, domain)))
            .children(feedback(s, pane, &Target::Pack(id.into()))),
    )
}

/// The row's one change for a project with no kind: back to its kind's
/// default, or back to the pack it had.
fn offer_button(s: &InWindow, pane: u64, id: &str, offer: rules::Offer, enabled: bool) -> El {
    let words = offer.button();
    let action = Action::PackOffer {
        project: id.into(),
        offer,
    };
    // The button names a pack, and a pack's name can be long: the button
    // stops at a width and its words give way, while its spoken label keeps
    // the whole name.
    button(s, pane, &words, action, Tone::Plain, enabled)
        .min_w(0.)
        .shrink()
}

/// The question under the pack row, asked before the pack changes. It stands
/// under the row's value, past the row's label.
fn pack_question(
    s: &InWindow,
    pane: u64,
    question: &PackQuestion,
    domain: rules::DomainWords<'_>,
) -> El {
    let aim = super::packs::aim(s, question);
    let words = rules::question(&question.offer, question.answer.as_ref(), domain, aim);
    // The buttons stand under a parent keyed by the question and what its
    // change would reach, so a press held while another question replaces
    // it, or while its pick changes, lands on nothing; each button keeps
    // its own key for the keyboard.
    let reviewed = format!(
        "projects-pack-question-{}-{}-{}",
        question.number,
        match aim {
            rules::Aim::Preview => "default".into(),
            rules::Aim::Pack(pack) => super::packs::pick_key(pack),
            rules::Aim::Gone => "gone".into(),
        },
        words.action.is_some()
    );
    let free = s.panes.projects.sending.is_none();
    let mut buttons = vec![button(
        s,
        pane,
        words.close,
        Action::PackCancel,
        Tone::Plain,
        free,
    )];
    buttons.extend(words.action.map(|action| {
        button(
            s,
            pane,
            &action,
            Action::PackConfirm(question.number),
            Tone::Strong,
            free,
        )
    }));
    question_card(
        s,
        QuestionCard {
            key: "projects-pack-change",
            title: words.title,
            says: words.says,
            says_names: false,
            buttons_key: Some(reviewed),
            buttons,
        },
    )
}

/// A question asked under a row of a project's page before the change it
/// names is made: what the card shows.
pub(super) struct QuestionCard {
    pub(super) key: &'static str,
    pub(super) title: String,
    pub(super) says: Option<String>,
    /// What the card says names packs, whose names may have no place to
    /// break.
    pub(super) says_names: bool,
    /// A key for the row of buttons, which changes with what they would
    /// act on: a press held while it changes lands on nothing.
    pub(super) buttons_key: Option<String>,
    pub(super) buttons: Vec<El>,
}

/// The card a question stands on. It stands under the row's value, past
/// the row's label, with its buttons at its end.
pub(super) fn question_card(s: &InWindow, question: QuestionCard) -> El {
    let p = &s.palette;
    let mut buttons = row()
        .w_full()
        .min_w(0.)
        .center_y()
        .justify_end()
        .gap(S8)
        .children(question.buttons);
    if let Some(key) = question.buttons_key {
        buttons = buttons.key(key);
    }
    let says_names = question.says_names;
    let card = col()
        .key(question.key)
        .grow(1.)
        .min_w(0.)
        .shrink()
        .gap(S8)
        .px(S12)
        .py(S10)
        .radius(RADIUS_CARD)
        .fill(p.sheet)
        .border(1., p.rule)
        .border_layout()
        .shadow(1., 3., p.shadow.alpha(0.07))
        // The title names packs, whose names may have no place to break.
        .child(
            line(question.title, 12., MEDIUM, p.ink)
                .min_w(0.)
                .wrap_anywhere(),
        )
        .children(question.says.map(|says| {
            let says = text(says)
                .font(TextStyle::new(12., REGULAR).lh(17.))
                .color(p.ink_2)
                .min_w(0.);
            if says_names {
                says.wrap_anywhere()
            } else {
                says.wrap()
            }
        }))
        .child(buttons);
    row().w_full().min_w(0.).pl(108.).child(card)
}

fn project_folder(
    s: &InWindow,
    pane: u64,
    project: Option<&str>,
    index: usize,
    folder: &rules::Folder<'_>,
    computer: &str,
) -> El {
    let p = &s.palette;
    let path = folder.path;
    let target = Target::Approval(path.into());
    let approved = folder.state() == Some(ApprovalState::Approved);
    let reason = folder
        .record
        .and_then(|record| {
            record.reason.as_deref().or_else(|| {
                record
                    .approval
                    .as_ref()
                    .and_then(|approval| approval.reason.as_deref())
            })
        })
        .or_else(|| {
            project.and_then(|id| {
                s.data
                    .projects
                    .facts
                    .folder_reasons
                    .get(&(id.into(), path.into()))
                    .map(String::as_str)
            })
        });
    let remote = folder
        .record
        .and_then(|record| record.remotes.as_ref())
        .and_then(|remotes| remotes.iter().find_map(|remote| remote.url()));
    let mut row = row()
        .key(format!("projects-folder:{index}"))
        .w_full()
        .min_w(0.)
        .gap(S12)
        .py(S6)
        .center_y()
        .child(icon(&icons::FOLDER, 16., p.ink_3).a11y_hidden())
        .child(
            col()
                .grow(1.)
                .min_w(0.)
                .shrink()
                .child(super::computers::computer_line(s, computer))
                .child(path_line(s, path))
                .children(
                    remote.map(|remote| line(remote, 11., REGULAR, p.ink_3).min_w(0.).truncate()),
                )
                .children(reason.filter(|_| !approved).map(|reason| {
                    line(reason, 11., REGULAR, p.ink_3)
                        .min_w(0.)
                        .wrap_anywhere()
                })),
        );
    if approved {
        row = row.child(
            rune::row()
                .gap(S4)
                .center_y()
                .child(icon(&icons::CHECK, 14., p.ok).a11y_hidden())
                .child(line("Approved", 12., REGULAR, p.ink_3)),
        );
    } else if folder.state() == Some(ApprovalState::Unapproved)
        && !s.panes.projects.prompted_write_pending()
    {
        row = row.child(button(
            s,
            pane,
            "Approve",
            Action::Approve(path.into()),
            Tone::Strong,
            s.panes.projects.sending.is_none(),
        ));
    }
    col()
        .w_full()
        .min_w(0.)
        .child(row)
        .children(feedback(s, pane, &target))
}

fn agents(
    s: &InWindow,
    pane: u64,
    tree: Tree<'_>,
    project: Option<&str>,
    known: &super::computers::Known<'_>,
) -> El {
    let head = tree.head.is_some();
    let count = usize::from(head) + tree.hired.len();
    // The computer each one is on, as its own place names it.
    let on = |agent: &FleetAgentIdentity| known.head(s, &agent.agent_id).map(str::to_owned);
    let rows = if count > 12 {
        let entries = tree
            .head
            .into_iter()
            .chain(tree.hired)
            .map(|agent| (agent.clone(), on(agent)))
            .collect();
        detail_rows(
            s,
            "projects-agent-scroll",
            entries,
            36.,
            |(agent, _): &(FleetAgentIdentity, Option<String>)| agent.agent_id.clone(),
            move |s, index, (agent, computer)| {
                agent_row(
                    s,
                    agent,
                    head && index == 0,
                    head && index > 0,
                    pane,
                    computer.as_deref(),
                )
            },
        )
    } else {
        col()
            .w_full()
            .min_w(0.)
            .children(
                tree.head
                    .map(|agent| agent_row(s, agent, true, false, pane, on(agent).as_deref())),
            )
            .children(
                tree.hired
                    .into_iter()
                    .map(|agent| agent_row(s, agent, false, head, pane, on(agent).as_deref())),
            )
    };
    col()
        .key("projects-alfonsos")
        .w_full()
        .min_w(0.)
        .child(list_caption(s, "Fonsos", (count != 0).then_some(count)))
        .child(rows)
        .children((count == 0).then(|| {
            line(
                "No Fonso works in this project.",
                12.,
                REGULAR,
                s.palette.ink_3,
            )
        }))
        .children(project.map(|id| {
            row().pt(S8).child(button(
                s,
                pane,
                "Hire a Fonso…",
                Action::Hire(id.into()),
                Tone::Plain,
                true,
            ))
        }))
}

fn detail_rows<T: 'static>(
    s: &App,
    key: &'static str,
    entries: Vec<T>,
    height: f32,
    id: impl Fn(&T) -> String + 'static,
    one: impl Fn(&App, usize, &T) -> El + 'static,
) -> El {
    let count = entries.len();
    let rows = Rc::new(entries);
    let keys = Rc::clone(&rows);
    // Like a workspace's projects, these rows scroll with the page.
    col().key(key).w_full().min_w(0.).child(
        col()
            .w_full()
            .min_w(0.)
            .growth(GrowthSpec::default())
            .virtual_rows(
                count,
                height,
                move |_: &App, index| format!("{key}-{}", id(&keys[index])).into(),
                move |s: &App, index| col().w_full().child(one(s, index, &rows[index])),
            )
            .virtual_rows_version((
                Shown::version(&s.data.projects),
                Shown::version(&s.panes.projects),
                Shown::version(&s.data.fleet),
                // The computer each row names.
                Shown::version(&s.data.project_computers),
                s.data.computer_names_stamp(),
                crate::shown::ShownBy::version(&s.data.places),
            )),
    )
}

fn agent_row(
    s: &App,
    identity: &FleetAgentIdentity,
    head: bool,
    child: bool,
    pane: u64,
    computer: Option<&str>,
) -> El {
    let p = &s.palette;
    let name = &identity.display_name;
    let words = if identity.role == FleetAgentRole::Hiree {
        "hired Fonso"
    } else {
        "head"
    };
    let purpose = s
        .data
        .details
        .by_agent
        .get(&identity.agent_id)
        .and_then(|details| details.purpose.as_deref())
        .filter(|_| !head);
    let item = row()
        .key(Action::Agent(identity.agent_id.clone()).id())
        .w_full()
        .min_w(0.)
        .radius(4.)
        .gap(S10)
        .center_y()
        .h(36.)
        .pl(if child { 26. } else { 0. })
        .children(child.then(|| icon(&icons::CORNER_DOWN_RIGHT, 14., p.ink_4).a11y_hidden()))
        .children(
            s.agent(&identity.agent_id)
                .map(|agent| avatar(s, agent, 24.).a11y_hidden()),
        )
        .child(
            line(name, 13., REGULAR, p.ink)
                .min_w(0.)
                .shrink()
                .truncate(),
        )
        .children(head.then(|| crate::ui::kit::tag(s, "Head", crate::ui::kit::Tone::Plain, None)))
        // What a hire is in charge of, when the app holds it: one line that
        // gives way before the name does.
        .children(purpose.map(|purpose| {
            line(purpose, 12., REGULAR, p.ink_3)
                .grow(1.)
                .min_w(0.)
                .shrink()
                .truncate()
        }))
        // The computer it is on stands at the row's end.
        .children((purpose.is_none() && computer.is_some()).then(|| rune::el().grow(1.).min_w(0.)))
        .children(computer.map(|computer| super::computers::badge(s, computer)));
    // The computer it is on is said with it, as the row shows it.
    let on = computer
        .map(|computer| format!(", {computer}"))
        .unwrap_or_default();
    if let Some(action) = open_agent(s, identity) {
        item.role("button")
            .label(format!("Show Fonso {name}, {words}{on}"))
            .focusable(true)
            .hover_fill(p.sheet_2)
            .cursor(Cursor::Pointer)
            .on_press(move |s: &mut App, tx: &mut Tx| {
                actions::activate(s, action.clone(), pane, tx)
            })
    } else {
        item.role("label").label(format!("{name}, {words}{on}"))
    }
}

fn open_agent(s: &App, identity: &FleetAgentIdentity) -> Option<Action> {
    // A hire is an Alfonso like any other, so its row opens its page too.
    s.agent(&identity.agent_id)
        .is_some()
        .then(|| Action::Agent(identity.agent_id.clone()))
}

/// Why "Hire a workspace head…" can't hire yet: a workspace head works in
/// its workspace's folder, which must be set and approved on this computer.
pub(super) fn cto_blocked(
    workspace: &alfonso_core::wire::projects::Workspace,
) -> Option<&'static str> {
    let set = workspace.root.as_ref().is_some_and(Option::is_some);
    let approved = workspace
        .approval
        .as_ref()
        .is_some_and(|approval| approval.state == ApprovalState::Approved);
    alfonso_core::panes::hire::cto_blocked(set, approved)
}

fn summary(parts: [Option<String>; 2]) -> Option<String> {
    let parts: Vec<_> = parts.into_iter().flatten().collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

fn approval_words(state: ApprovalState) -> Option<&'static str> {
    match state {
        ApprovalState::Approved => Some("Approved"),
        ApprovalState::Unapproved => Some("Not approved"),
        ApprovalState::Unknown => None,
    }
}

pub(super) fn path_line(s: &App, path: &str) -> El {
    let path = alfonso_core::visible_text::folder(path);
    text(path.clone())
        .label(alfonso_core::visible_text::spoken(&path))
        .font(
            TextStyle::new(11.5, REGULAR)
                .mono()
                .lh(11.5 * super::super::LINE_HEIGHT),
        )
        .color(s.palette.ink)
        .min_w(0.)
        .shrink()
        .truncate_middle()
        .help(path)
}

pub(super) fn feedback(s: &InWindow, pane: u64, key: &Target) -> Option<El> {
    let state = s.panes.projects.feedback.get(key)?;
    // A paired form's Try again counts only for the change it was drawn for.
    let retry = match key {
        Target::PairedForm(_, number) => s
            .panes
            .projects
            .form
            .as_ref()
            .filter(|form| form.number == *number)
            .map(|form| super::paired::retry_action(form, key.clone())),
        _ => None,
    }
    .unwrap_or_else(|| Action::Retry(key.clone()));
    let offer_line = state.cannot_ask_first.as_deref().map_or_else(
        || crate::ui::setup_offer::OfferedLine::unchanged(&state.words),
        |first| crate::ui::setup_offer::cannot_ask(s, first, &state.words),
    );
    let id = match key {
        Target::Approval(path) => format!("approval-{path}"),
        Target::Domain(id) => format!("domain-{id}"),
        Target::WorkspaceFolder(id) => format!("workspace-folder-{id}"),
        Target::Pack(id) => format!("pack-{id}"),
        Target::Form(number) => format!("form-{number}"),
        Target::Name(id) => format!("name-{id}"),
        Target::Move(id) => format!("move-{id}"),
        Target::Removal(number) => format!("removal-{number}"),
        Target::PairedForm(machine, number) => format!("paired-form-{machine}-{number}"),
        Target::PairedWorkspaceFolder(machine, workspace) => {
            format!("paired-folder-{machine}-{workspace}")
        }
        Target::PairedApproval(_) => "paired-approval".into(),
    };
    let button_key = format!("projects-setup-operator-prompt-{id}");
    Some(
        row()
            .w_full()
            .min_w(0.)
            .center_y()
            .gap(S8)
            .child(
                crate::ui::setup_offer::element(s, &button_key, &offer_line, |words| {
                    crate::ui::refusal_text(
                        words,
                        !s.windows.get(s.id()).gate.looks_only(),
                        |words| line(words, 12., REGULAR, s.palette.ink_3),
                    )
                    .min_w(0.)
                    .wrap_anywhere()
                })
                .min_w(0.)
                .grow(1.)
                .shrink(),
            )
            .children(state.retry.is_some().then(|| {
                button(
                    s,
                    pane,
                    "Try again",
                    retry.clone(),
                    Tone::Plain,
                    s.panes.projects.sending.is_none() && super::paired::retry_allowed(s, key),
                )
            })),
    )
}

/// The pane's controls in pane `pane` of the window `which`, by key in the
/// order Tab reaches them; `None` for one Return doesn't press, such as the
/// search field.
pub(super) fn controls(s: &App, which: impl Which, pane: u64) -> Vec<(String, Option<Action>)> {
    let narrow = narrow(s, which, pane);
    if let Some(form) = s.panes.projects.form_in(s.windows.id_of(which), pane) {
        return forms::controls(s, form);
    }
    let mut keys = Vec::new();
    let selected = selection(s, which);
    let on_detail = !narrow || (s.windows.get(which).panes.projects.opened && selected.is_some());
    if !narrow || !on_detail {
        keys.push((SEARCH.into(), None));
        if crate::dialog::import049::offered(s) {
            keys.push((Action::Import049.id(), Some(Action::Import049)));
        }
        if s.panes.projects.sending.is_none() {
            keys.push((Action::AddWorkspace.id(), Some(Action::AddWorkspace)));
        }
    }
    if !on_detail {
        return keys;
    }
    let entry = |action: Action| (action.id(), Some(action));
    let window = s.windows.id_of(which);
    // A Bring files review in place of the page offers only its own
    // controls, in the order it draws them.
    if let Some(view) = bring::view(s, window, pane) {
        keys.extend(
            view.controls()
                .into_iter()
                .map(|(key, action)| (key, Some(action))),
        );
        return keys;
    }
    if narrow {
        keys.push(entry(Action::Back));
    }
    match selected {
        Some(Selection::Workspace(group)) => {
            let workspace = group
                .group
                .workspace
                .expect("a workspace detail is a workspace");
            if let Some(id) = workspace.workspace_id.as_deref() {
                if s.panes.projects.sending.is_none() {
                    keys.push(entry(Action::AddProject {
                        workspace: id.into(),
                        name: workspace.name.clone(),
                    }));
                    if !id.is_empty() {
                        keys.push(entry(Action::WorkspaceMore(id.into())));
                    }
                    keys.push(entry(Action::FolderMenu(id.into())));
                }
                let target = Target::WorkspaceFolder(id.into());
                if has_retry(s, &target) {
                    keys.push(entry(Action::Retry(target)));
                }
                keys.extend(super::paired_folders::controls(
                    s,
                    s.windows.id_of(which),
                    pane,
                    id,
                ));
            }
            keys.extend(super::heads::controls(s, workspace));
            for (index, row) in group.projects.iter().enumerate() {
                keys.push(entry(Action::WorkspaceProject {
                    row: index,
                    pick: row.key(),
                }));
            }
        }
        Some(Selection::Unplaced(group)) => {
            for (index, row) in group.projects.iter().enumerate() {
                keys.push(entry(Action::WorkspaceProject {
                    row: index,
                    pick: row.key(),
                }));
            }
        }
        Some(Selection::Project { row, .. }) => {
            let (opening, under_folders) = bring::page_controls(s, window, pane);
            // The rename field and its buttons where it is open, or else the
            // More button beside the name.
            if let Some(id) = row.project.id() {
                let renaming = s
                    .panes
                    .projects
                    .renaming_in(window, pane)
                    .is_some_and(|renaming| renaming.project == id);
                if renaming {
                    keys.extend(super::changes::rename_controls(s, window, pane));
                } else if !s.panes.projects.prompted_write_pending() {
                    keys.push(entry(Action::More(id.into())));
                }
                let target = Target::Move(id.into());
                if has_retry(s, &target) {
                    keys.push(entry(Action::Retry(target)));
                }
            }
            keys.extend(opening.into_iter().map(|(key, action)| (key, Some(action))));
            for folder in rules::folders(row.project) {
                if folder.state() == Some(ApprovalState::Unapproved)
                    && s.panes.projects.sending.is_none()
                {
                    keys.push(entry(Action::Approve(folder.path.into())));
                }
                let target = Target::Approval(folder.path.into());
                if has_retry(s, &target) {
                    keys.push(entry(Action::Retry(target)));
                }
            }
            if let Some(id) = row.project.id() {
                keys.extend(
                    paired_approval::project_controls(s, id)
                        .into_iter()
                        .map(entry),
                );
            }
            keys.extend(
                under_folders
                    .into_iter()
                    .map(|(key, action)| (key, Some(action))),
            );
            if let Some(id) = row.project.id() {
                if let Some(action) =
                    github_connection(s, row.project).and_then(|offer| offer.button)
                {
                    keys.push(entry(Action::GithubConnection(action)));
                }
                if let Some(review) = super::kind::shown_in(s, window, pane, id) {
                    keys.extend(super::kind::controls(s, review).into_iter().map(entry));
                } else if let Some(present) = s.data.projects.facts.domains.get(id)
                    && s.panes.projects.sending.is_none()
                {
                    keys.push(entry(Action::DomainMenu {
                        project: id.into(),
                        present: present.clone(),
                    }));
                }
                let target = Target::Domain(id.into());
                if has_retry(s, &target) {
                    keys.push(entry(Action::Retry(target)));
                }
                for action in pack_controls(s, window, pane, id) {
                    keys.push(entry(action));
                }
                let target = Target::Pack(id.into());
                if has_retry(s, &target) {
                    keys.push(entry(Action::Retry(target)));
                }
            }
            if let Some(tree) = rules::tree(&s.data.fleet, row.project) {
                for agent in tree.head.into_iter().chain(tree.hired) {
                    if let Some(action) = open_agent(s, agent) {
                        keys.push(entry(action));
                    }
                }
                if let Some(id) = row.project.id() {
                    keys.push(entry(Action::Hire(id.into())));
                }
            }
        }
        None => {}
    }
    keys
}

/// The pack row's controls in the order they are drawn in `pane` of the
/// window `window`: the row's own button, or the question's buttons in its
/// place where it was asked.
fn pack_controls(s: &App, window: WindowId, pane: u64, id: &str) -> Vec<Action> {
    let state = &s.panes.projects;
    let facts = &s.data.projects.facts;
    let Some(read) = facts.packs.get(id) else {
        return Vec::new();
    };
    if state.sending.is_some() || rules::pack_row(read, facts.defaults.get(id), None).is_none() {
        return Vec::new();
    }
    if let Some(picker) = state
        .pack_picker_in(window, pane)
        .filter(|picker| picker.project == id)
    {
        return super::packs::controls(s, picker);
    }
    match state
        .pack_question_in(window, pane)
        .filter(|question| question.project == id)
    {
        Some(question) => {
            let aim = super::packs::aim(s, question);
            let offered = rules::question(&question.offer, question.answer.as_ref(), None, aim)
                .action
                .is_some();
            let mut actions = vec![Action::PackCancel];
            if offered {
                actions.push(Action::PackConfirm(question.number));
            }
            actions
        }
        None => match facts.domains.get(id) {
            Some(Some(domain)) => vec![Action::PackPicker {
                project: id.into(),
                domain: domain.clone(),
            }],
            _ => rules::pack_offer(read, super::packs::back_to(s, id))
                .map(|offer| Action::PackOffer {
                    project: id.into(),
                    offer,
                })
                .into_iter()
                .collect(),
        },
    }
}

pub(super) fn has_retry(s: &App, target: &Target) -> bool {
    s.panes.projects.sending.is_none()
        && s.panes
            .projects
            .feedback
            .get(target)
            .is_some_and(|feedback| feedback.retry.is_some())
        && super::paired::retry_allowed(s, target)
}

pub(super) fn focus_next(s: &App, pane: u64, reverse: bool, tx: &mut Tx) -> bool {
    let keys = controls(s, tx.window_key(), pane);
    let focus = tx
        .focused()
        .and_then(|current| keys.iter().position(|(key, _)| key == current));
    let next = match (focus, reverse) {
        (Some(index), true) => index.checked_sub(1).and_then(|i| keys.get(i)),
        (Some(index), false) => keys.get(index + 1),
        (None, false) => keys.first(),
        (None, true) => keys.last(),
    };
    if let Some((id, _)) = next {
        tx.scroll_into_view_in(DETAIL, id.clone());
        crate::ui::focus_when_shown(tx, id.clone());
    } else {
        crate::ui::focus(tx, pane_key(pane));
    }
    true
}

pub(super) fn action(s: &App, which: impl Which, pane: u64, focus: Option<&str>) -> Option<Action> {
    let focus = focus?;
    controls(s, which, pane)
        .into_iter()
        .find(|(key, _)| key == focus)?
        .1
}
