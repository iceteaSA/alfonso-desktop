//! The pages, words and keyboard picks of Settings, without a window.

use std::borrow::Cow;

use serde_json::Value;

use crate::panes::settings::state::SettingsState;
use crate::wire::health::ModuleNames;
use crate::wire::settings::{
    DraftKey, DraftPart, Field, ModuleRow, Modules, RefusalReason, RefusedFiles, Schema, Show,
    Status, displayed,
};

/// The color behind Alfonso in the app's icon, and the systems Settings
/// offers it on.
pub mod app_icon;
/// Whether settings and program files need the person's approval before
/// CortexKit uses them, and turning that on and off.
pub mod approval;
/// The number that says how soon a Fonso goes ahead with the default for a
/// question no one answers, which Agent Coordination's settings hold.
pub mod autonomy;
/// The line under Browser and Computer Use's Fonso browser setting that
/// says whether Google Chrome is ready on this computer.
pub mod browser;
/// Settings that need a module or a system this computer lacks, and ones
/// shown only while another setting has a value.
pub mod dependencies;
/// Which settings a page shows for the person's technical level.
pub mod depth;
/// Controls and words for changes that have not been approved.
pub mod editing;
/// A change made in a module's settings file outside this app, which waits
/// for approval, and its review.
pub mod file_change;
/// What the foot under a module's pages says about its draft.
pub mod foot;
/// Forms and groups defined by the schema.
pub mod forms;
/// Which level a page reads and when its two shows can be used together.
pub mod levels;
/// The open-source projects inside the app and their license texts.
pub mod licenses;
/// The providers a Voice and Media batch request limit can be added for,
/// and the words of that limit's page and Add sheet.
pub mod media_limits;
/// The models this computer's AI Model Routing lists, which a setting that
/// names models is offered.
pub mod models;
/// Where a window is in Settings for its Back and Forward, and the parents
/// over a setting's own page.
pub mod navigation;
pub mod plan_parts;
/// A typical task under the saved Routing rules, without running a model.
pub mod preview;
/// A project's personal settings, which a module keeps per project in the
/// person's own file, as rows of that project's page.
pub mod project_rows;
/// What the person reads before approving a plan.
pub mod review;
/// What a module's page shows when it is the routing provider's, and the
/// account fallback only a provider's own setting may allow.
pub mod routing;
/// AI Model Routing's own page, which stands in place of its list of
/// settings while routing serves it: a draft every window shares, one save
/// at its end, and what each of its tabs shows.
pub mod routing_page;
/// What one setting's row says, and the groups of a module's page.
pub mod rows;
pub mod safety;
pub mod scenes;
/// A schedule setting's picker: off, every day, every week or its own
/// cron text.
pub mod schedule;
/// The workspaces and projects a module's page can be read and changed at.
pub mod scope;
/// Finding settings by their words across every module.
pub mod search;
/// Feature switches and vault key rows.
pub mod setup;
pub mod shared;
pub mod software;
pub mod state;
/// A number setting kept in a unit of time, size or percent: how its box
/// shows the value and reads what is typed.
pub mod units;
/// What the Updates page and the title bar's Updates entry show.
pub mod updates;
/// Validation reasons, fix counts and navigation targets.
pub mod validation;
mod visibility;
pub mod words;

pub use visibility::Visibility;

/// Which page of Settings shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Page {
    /// Theme and appearance controls, where the app offers them. Settings
    /// opens here.
    #[default]
    Appearance,
    /// One module's settings, by module id, every section on one page.
    Module(String),
    /// One setting with many values (a list, a value per key, a list of
    /// entries) on its own page: the module's id and the setting's pointer.
    Values(String, String),
    /// Running CortexKit's setup again on this computer, and choosing the
    /// parts it runs.
    Setup,
    /// What macOS lets CortexKit's programs do on this Mac. Listed only
    /// while Subconscious lists something that needs a permission.
    ComputerPermissions,
    /// Updates to this computer's own software and to the catalog's
    /// packages. Listed only while the app has somewhere to read them from.
    Updates,
    /// How careful CortexKit is on this computer: its safety level, and
    /// changing it.
    Safety,
    /// Whether settings and program files need the person's approval on this
    /// computer. Listed only while its service keeps updates working with
    /// approval on.
    Approval,
    /// Dollar limits on money that is really charged, and what was spent
    /// against each: the Spending Tracker's limits on this computer.
    Spending,
    /// Check a task: which model the routing provider's saved rules give a
    /// typical task, by the provider's module id. It shows no settings and
    /// holds no draft; the list down the left marks the provider's entry.
    Check(String),
    /// The open-source projects inside the app. The last page of the list.
    Licenses,
    /// One of those projects, by its name and version, with its license
    /// texts. It has no entry of its own in the list down the left.
    License { name: String, version: String },
}

impl Page {
    /// The module whose settings the page shows, if any.
    pub fn module(&self) -> Option<&str> {
        match self {
            Self::Module(id) | Self::Values(id, _) => Some(id),
            Self::Appearance
            | Self::Setup
            | Self::ComputerPermissions
            | Self::Updates
            | Self::Safety
            | Self::Approval
            | Self::Spending
            | Self::Check(_)
            | Self::Licenses
            | Self::License { .. } => None,
        }
    }

    /// The module whose entry in the list down the left stands for the
    /// page: the module of its settings, or the provider a check is for.
    pub fn listed_module(&self) -> Option<&str> {
        match self {
            Self::Check(id) => Some(id),
            _ => self.module(),
        }
    }

    /// The page whose entry in the list down the left stands for this one:
    /// a module's for the pages of its settings, Licenses for a project's,
    /// and otherwise the page itself.
    pub fn entry(&self) -> Page {
        match self {
            Self::License { .. } => Self::Licenses,
            _ => self
                .listed_module()
                .map_or_else(|| self.clone(), |id| Self::Module(id.to_owned())),
        }
    }
}

/// One entry in the list of Settings pages down the left: Settings' own
/// pages and one per module that has settings. A module is listed by the
/// one name the person reads, never with the name it has inside CortexKit.
pub struct NavPage {
    /// The page the entry opens.
    pub page: Page,
    /// The row's title and spoken label.
    pub label: String,
    /// The heading immediately above this row, if any.
    pub heading: Option<&'static str>,
}

/// The heading over the modules in the list down the left.
pub const MODULES_HEADING: &str = "MODULES";

fn nav_entry(page: Page, label: String, heading: Option<&'static str>) -> NavPage {
    NavPage {
        page,
        label,
        heading,
    }
}

/// A module as the list down the left and its page name it.
pub struct ModuleEntry<'a> {
    pub row: &'a ModuleRow,
    /// The name the person reads, by [`module_title`].
    pub title: String,
}

/// Whether a module belongs in the list down the left: it has settings, or
/// its settings haven't been read yet. A module whose schema reads with no
/// settings, or only with ones it marks hidden, has nothing to show.
pub fn has_settings(state: &SettingsState, module: &str) -> bool {
    !matches!(
        state.schemas.get(module),
        Some(Ok(schema)) if schema.fields.iter().all(dependencies::hidden)
    )
}

/// The modules Subconscious lists that have settings, in readable-name
/// order, as the list down the left shows them.
pub fn ordered_modules<'a>(state: &'a SettingsState, names: &ModuleNames) -> Vec<ModuleEntry<'a>> {
    ordered_modules_where(state, names, |id| has_settings(state, id))
}

fn ordered_modules_where<'a>(
    state: &'a SettingsState,
    names: &ModuleNames,
    has_page: impl Fn(&str) -> bool,
) -> Vec<ModuleEntry<'a>> {
    let mut modules: Vec<_> = listed(Some(state))
        .iter()
        .filter(|row| has_page(&row.module_id))
        .map(|row| ModuleEntry {
            row,
            title: module_title(row, names),
        })
        .collect();
    modules.sort_by_cached_key(|module| module.title.to_lowercase());
    modules
}

/// The settings list in readable-name order: Settings' own pages, then
/// every module that has settings under one heading, then Licenses.
pub fn form_navigation(
    state: &SettingsState,
    names: &ModuleNames,
    appearance: bool,
) -> Vec<NavPage> {
    form_navigation_with(state, names, appearance, Listed::default())
}

/// Which of Settings' own pages the app can show now, besides those it
/// always lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Listed {
    pub computer_permissions: bool,
    pub updates: bool,
    pub approval: bool,
}

/// [`form_navigation`], with the pages of `own` listed among Settings' own
/// pages: Settings protection after the safety level, the others after Setup.
pub fn form_navigation_with(
    state: &SettingsState,
    names: &ModuleNames,
    appearance: bool,
    own: Listed,
) -> Vec<NavPage> {
    navigation_from(ordered_modules(state, names), appearance, own)
}

fn navigation_from(modules: Vec<ModuleEntry<'_>>, appearance: bool, own: Listed) -> Vec<NavPage> {
    let mut pages = Vec::new();
    if appearance {
        pages.push(nav_entry(Page::Appearance, APPEARANCE_TITLE.into(), None));
        pages.push(nav_entry(Page::Safety, safety::TITLE.into(), None));
        if own.approval {
            pages.push(nav_entry(Page::Approval, approval::TITLE.into(), None));
        }
        pages.push(nav_entry(
            Page::Spending,
            crate::panes::spending::TITLE.into(),
            None,
        ));
        pages.push(nav_entry(Page::Setup, SETUP_TITLE.into(), None));
        if own.computer_permissions {
            pages.push(nav_entry(
                Page::ComputerPermissions,
                computer_permissions::TITLE.into(),
                None,
            ));
        }
        if own.updates {
            pages.push(nav_entry(Page::Updates, updates::TITLE.into(), None));
        }
    }
    pages.extend(modules.into_iter().enumerate().map(|(i, module)| {
        nav_entry(
            Page::Module(module.row.module_id.clone()),
            module.title,
            (i == 0).then_some(MODULES_HEADING),
        )
    }));
    // Last, after the modules, and listed whether or not its file is there.
    if appearance {
        pages.push(nav_entry(Page::Licenses, licenses::TITLE.into(), None));
    }
    pages
}

/// Puts `module` into the list as `title`, among the modules by its name,
/// when it isn't there: AI Model Routing's own page keeps the person's
/// changes also while Subconscious doesn't list the module, and the list is
/// the way back to them.
pub fn keep_listed(pages: &mut Vec<NavPage>, module: &str, title: String) {
    let is_module = |item: &NavPage| matches!(item.page, Page::Module(_));
    let page = Page::Module(module.to_owned());
    if pages.iter().any(|item| item.page == page) {
        return;
    }
    let first = pages.iter().position(is_module).unwrap_or(pages.len());
    let name = title.to_lowercase();
    let at = pages[first..]
        .iter()
        .position(|item| item.label.to_lowercase() > name)
        .map_or(pages.len(), |after| first + after);
    // The heading stands over whichever module is first.
    let heading = (at == first).then_some(MODULES_HEADING);
    if heading.is_some()
        && let Some(second) = pages.get_mut(at)
    {
        second.heading = None;
    }
    pages.insert(at, nav_entry(page, title, heading));
}

/// How many changes not approved yet `page` holds, at every level: a
/// module's own changes on its page, the spending limits' on Spending. A
/// draft that holds only values to fix counts none here; its page is
/// marked for fixing instead.
pub fn draft_count(state: &SettingsState, page: &Page) -> usize {
    let belongs = |key: &DraftKey| match page {
        Page::Module(id) | Page::Values(id, _) => {
            key.module_id == *id && key.part == DraftPart::Module
        }
        Page::Spending => key.part == DraftPart::SpendLimits,
        Page::Appearance
        | Page::Setup
        | Page::ComputerPermissions
        | Page::Updates
        | Page::Safety
        | Page::Approval
        | Page::Check(_)
        | Page::Licenses
        | Page::License { .. } => false,
    };
    state
        .drafts
        .iter()
        .filter(|(key, _)| belongs(key))
        .map(|(_, draft)| draft.held().len())
        .sum()
}

fn read_schema<'a>(state: &'a SettingsState, module: &str) -> Option<&'a Schema> {
    state.schemas.get(module)?.as_ref().ok()
}

/// Moves to the next or previous page of the list down the left, wrapping
/// at the ends. A page with no entry of its own counts as the one whose
/// entry stands for it ([`Page::entry`]).
pub fn step_nav(pages: &[NavPage], current: &Page, by: isize) -> Page {
    if pages.is_empty() {
        return current.clone();
    }
    let entry = current.entry();
    let at = pages
        .iter()
        .position(|item| item.page == entry)
        .map_or(if by < 0 { 0 } else { -1 }, |at| at as isize);
    pages[(at + by).rem_euclid(pages.len() as isize) as usize]
        .page
        .clone()
}

pub use crate::appearance::{Accent, AppIcon, Theme};

pub const APPEARANCE_TITLE: &str = "Appearance & input";
pub const APPEARANCE_CAPTION: &str = "How this window looks on this computer.";
/// The page is called Setup, not CortexKit: the status page about
/// CortexKit's modules already has that name.
pub const SETUP_TITLE: &str = "Setup";
pub const SETUP_CAPTION: &str = "What runs on this computer, and setting it up again.";
/// Settings' Setup page: each row's name, what it does, and its button.
pub const SETUP_ROWS: [(&str, &str, &str); 2] = [
    (
        "Add or remove modules",
        "Choose which parts CortexKit runs on this computer. Setup shows what it will change before it changes anything.",
        "Add or remove…",
    ),
    (
        "Run setup again",
        "Asks setup's questions again: this computer, its safety level, the search models. Nothing changes until you approve its plan.",
        "Run setup…",
    ),
];
/// The Setup page's list of what an earlier setup left undone.
pub const UNFINISHED: &str = "Not finished yet";
/// The list's button, which runs setup again for what it can take up.
pub const FINISH_SETUP: &str = "Finish setup…";

/// Whether another run of setup takes up any of `rows`. The person does the
/// others elsewhere, as their own words say.
pub fn setup_finishes(rows: &[crate::stack::Unfinished]) -> bool {
    rows.iter().any(|row| row.in_setup)
}

/// Which setup each of [`SETUP_ROWS`] starts.
pub const SETUP_ENTRIES: [crate::setup::inputs::Entry; 2] = [
    crate::setup::inputs::Entry::Choose,
    crate::setup::inputs::Entry::RunAgain,
];
pub const THEME_LABEL: &str = "Theme";
pub const THEMES: [Theme; 3] = [Theme::Light, Theme::Warm, Theme::Dark];
pub const ACCENT_LABEL: &str = "Accent";
pub const ACCENT_DESCRIPTION: &str =
    "The color of what is picked, of the keyboard's ring and of links.";
pub const ACCENTS: [Accent; 3] = [Accent::Ink, Accent::Blue, Accent::Violet];

/// The name printed on the chip and spoken by a screen reader.
pub fn theme_name(theme: Theme) -> &'static str {
    match theme {
        Theme::Light => "Light",
        Theme::Warm => "Warm",
        Theme::Dark => "Dark",
    }
}

/// The name printed on the chip and spoken by a screen reader.
pub fn accent_name(accent: Accent) -> &'static str {
    match accent {
        Accent::Ink => "Ink",
        Accent::Blue => "Blue",
        Accent::Violet => "Violet",
    }
}

/// Arrow keys stop at the ends; Return cycles, as on a module's choice row.
pub fn accent_key(accent: Accent, key: Key) -> Option<Accent> {
    let at = ACCENTS.iter().position(|choice| *choice == accent)?;
    let next = match key {
        Key::Left => at.saturating_sub(1),
        Key::Right => (at + 1).min(ACCENTS.len() - 1),
        Key::Enter => (at + 1) % ACCENTS.len(),
        _ => return None,
    };
    Some(ACCENTS[next])
}

#[cfg(test)]
mod appearance_tests {
    use super::*;

    #[test]
    fn appearance_comes_first_and_the_accents_move_in_list_order() {
        let pages = form_navigation(&SettingsState::default(), &ModuleNames::default(), true);
        assert_eq!(pages[0].page, Page::Appearance);
        assert_eq!(pages[1].page, Page::Safety);
        assert_eq!(pages[1].label, "Safety level");
        assert_eq!(pages[2].page, Page::Spending);
        assert_eq!(pages[2].label, "Spending");
        assert_eq!(pages[3].page, Page::Setup);
        assert_eq!(pages[3].label, "Setup");
        assert_eq!(pages[4].page, Page::Licenses);
        assert_eq!(pages[4].label, "Licenses");
        assert_eq!(pages.len(), 5, "the others are listed only when asked for");
        let own = |computer_permissions, updates| {
            listed(Listed {
                computer_permissions,
                updates,
                approval: false,
            })
        };
        fn listed(own: Listed) -> Vec<NavPage> {
            form_navigation_with(
                &SettingsState::default(),
                &ModuleNames::default(),
                true,
                own,
            )
        }
        let pages = listed(Listed {
            approval: true,
            ..Listed::default()
        });
        assert_eq!(pages[1].page, Page::Safety);
        assert_eq!(pages[2].page, Page::Approval);
        assert_eq!(pages[2].label, "Settings protection");
        assert_eq!(pages[3].page, Page::Spending);
        let pages = own(true, true);
        assert_eq!(pages[4].page, Page::ComputerPermissions);
        assert_eq!(pages[4].label, "Computer permissions");
        assert_eq!(pages[5].page, Page::Updates);
        let pages = own(false, true);
        assert_eq!(pages[4].page, Page::Updates);
        assert_eq!(pages[4].label, "Updates");
        assert_eq!(step_nav(&pages, &Page::Setup, 1), Page::Updates);
        assert_eq!(step_nav(&pages, &Page::Updates, -1), Page::Setup);
        let project = Page::License {
            name: "alpha".into(),
            version: "1.0.0".into(),
        };
        assert_eq!(step_nav(&pages, &project, -1), Page::Updates);
        assert_eq!(step_nav(&pages, &project, 1), Page::Appearance);
        assert_eq!(THEMES.map(theme_name), ["Light", "Warm", "Dark"]);
        assert_eq!(ACCENTS.map(accent_name), ["Ink", "Blue", "Violet"]);
        assert_eq!(accent_key(Accent::Ink, Key::Right), Some(Accent::Blue));
        assert_eq!(accent_key(Accent::Blue, Key::Right), Some(Accent::Violet));
        assert_eq!(accent_key(Accent::Violet, Key::Right), Some(Accent::Violet));
        assert_eq!(accent_key(Accent::Ink, Key::Left), Some(Accent::Ink));
        assert_eq!(accent_key(Accent::Violet, Key::Enter), Some(Accent::Ink));
        assert_eq!(accent_key(Accent::Blue, Key::Up), None);
    }

    /// The names of the modules listed, each with the heading over it.
    fn modules(pages: &[NavPage]) -> Vec<(&str, Option<&str>)> {
        pages
            .iter()
            .filter(|item| matches!(item.page, Page::Module(_)))
            .map(|item| (item.label.as_str(), item.heading))
            .collect()
    }

    #[test]
    fn a_module_kept_in_the_list_stands_by_its_name_under_the_one_heading() {
        let own = form_navigation(&SettingsState::default(), &ModuleNames::default(), true);
        let mut pages = own;
        let heading = Some(MODULES_HEADING);
        keep_listed(&mut pages, "m", "Model Runner".into());
        assert_eq!(modules(&pages), [("Model Runner", heading)]);
        keep_listed(&mut pages, "z", "Tools".into());
        keep_listed(&mut pages, "a", "AI Model Routing".into());
        let listed = [
            ("AI Model Routing", heading),
            ("Model Runner", None),
            ("Tools", None),
        ];
        assert_eq!(modules(&pages), listed);
        keep_listed(&mut pages, "a", "Another name".into());
        assert_eq!(modules(&pages), listed, "a module is listed once");
        assert_eq!(pages[0].page, Page::Appearance);
    }
}

/// The command-list title for opening this module's Settings page.
pub fn module_command(row: &ModuleRow, names: &ModuleNames) -> String {
    format!("Settings: {}", module_title(row, names))
}

/// Settings' own pages with a row of their own in the command list, in the
/// order of the list down the left: every one but Spending, which is a link to
/// Budgets.
pub fn own_commands(own: Listed) -> Vec<(Page, String)> {
    navigation_from(Vec::new(), true, own)
        .into_iter()
        .filter(|item| item.page != Page::Spending)
        .map(|item| (item.page, item.label))
        .collect()
}

/// Other words a person may type for `page` in the command list.
pub fn command_aliases(page: &Page) -> Option<&'static str> {
    match page {
        Page::Appearance => Some("theme, light, warm, accent, color, app icon, microphone"),
        Page::Setup => Some("install parts, repair, set up again"),
        Page::ComputerPermissions => {
            Some("macos, accessibility, screen recording, full disk access, calendar, contacts")
        }
        Page::Updates => Some("new version, upgrade"),
        Page::Safety => Some("open, balanced, careful, locked"),
        Page::Approval => Some("protect settings, lock, approve changes, settings approval"),
        Page::Licenses => Some("open source"),
        _ => None,
    }
}

/// The modules listed under Modules, in the order Subconscious lists them.
pub fn listed(state: Option<&SettingsState>) -> &[ModuleRow] {
    state
        .and_then(|state| state.modules.as_ref()?.as_ref().ok())
        .map_or(&[], |modules| &modules.modules)
}

/// What the list down the left says under its modules heading while it
/// waits for the first reply.
pub const MODULES_READING: &str = "Reading the modules\u{2026}";
/// What a page says when Subconscious no longer lists its module.
pub const MODULE_GONE: &str = "CortexKit no longer lists this module.";
/// What a setting's own page says when its module's settings, read in
/// full, no longer have that setting. The page stays; it never turns into
/// the module's page or another setting's.
pub const SETTING_GONE: &str = "This setting is no longer available.";
/// A module without a declaration may have settings elsewhere, or none.
pub const MODULE_NOT_MANAGED: &str = "No settings are available here.";
/// What the page of a module that declares an empty schema says: the module
/// is on CortexKit's settings but has nothing a person sets.
pub const MODULE_NO_SETTINGS: &str = crate::wire::settings::NO_DESCRIPTION;
/// What a module's page says while waiting for its settings.
pub const MODULE_READING: &str = "Reading its settings\u{2026}";

/// What stands on a module's page while there is no description of its
/// settings to build it from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Undescribed<'a> {
    /// It has no settings.
    NoSettings,
    /// The description couldn't be read, for this reason. It may be later.
    Unread(Cow<'a, str>),
}

/// What the kept reason `why` for a description that couldn't be read comes to
/// on the page of the module called `title`. CortexKit's service gives one
/// refusal for a module that isn't running and for one without settings;
/// whether the module `runs`, as the modules were listed last, tells them
/// apart.
pub fn undescribed<'a>(why: &'a str, runs: Option<bool>, title: &str) -> Undescribed<'a> {
    if why != MODULE_NO_SETTINGS {
        return Undescribed::Unread(why.into());
    }
    match runs {
        Some(true) => Undescribed::NoSettings,
        Some(false) => Undescribed::Unread(crate::wire::stopped(title).into()),
        None => Undescribed::Unread(format!("{title} couldn\u{2019}t give its settings.").into()),
    }
}

/// The heading above refused projects below the settings.
pub const REFUSED_HEADING: &str = "Refused project settings";
/// The label of the button for managing Magic Context settings elsewhere.
pub const DASHBOARD_LABEL: &str = "Open the Magic Context dashboard (settings)";
/// What a value with no setting reads as.
pub const NOT_SET: &str = "Not set";
/// The module whose dashboard manages its settings until it adopts Subconscious's settings.
pub const MAGIC_CONTEXT: &str = "magic-context";

/// What a count or size reads as while the module hasn't given it: never 0.
pub const ABSENT: &str = "\u{2014}";

/// The module's row, when Subconscious lists it.
pub fn module_row<'a>(state: &'a SettingsState, module: &str) -> Option<&'a ModuleRow> {
    listed(Some(state))
        .iter()
        .find(|row| row.module_id == module)
}

/// The warning about an unreadable file, if the watch or the page read names one.
pub fn file_warning(row: &ModuleRow, show: &Show) -> Option<String> {
    row.file_error.as_ref().or(show.file_error.as_ref()).map(|error| format!("Its settings file can\u{2019}t be read: {}. The settings last approved stay in effect until the file is fixed.", error.message))
}

/// One section of settings, in the order its page draws them.
pub struct Section<'a> {
    /// The section's key: the path of its group, "" for General, or, for a
    /// section its settings name with `x-ck-section`, that name after
    /// [`NAMED_SECTION_KEY`]. A path always starts with "/", so the three
    /// never meet.
    pub key: String,
    /// The heading printed above its fields.
    pub title: String,
    /// The help under the heading, when the module supplies it.
    pub help: Option<&'a str>,
    /// The group the section is made from; none for General or a named
    /// section.
    pub group: Option<&'a Field>,
    /// The fields listed under this heading.
    pub fields: Vec<&'a Field>,
}

/// What starts the key of a section its settings name with `x-ck-section`.
pub const NAMED_SECTION_KEY: &str = "x-ck-section:";

/// The loose settings on General, followed by the top-level groups and
/// the named sections, placed as `sections_by` says.
pub fn form_sections(fields: &[Field]) -> Vec<Section<'_>> {
    let mut sections = sections_by(fields, is_form_group);
    if sections
        .first()
        .is_none_or(|section| !section.key.is_empty())
        && setup::group_features(fields).any(|feature| feature.group.is_empty())
    {
        sections.insert(0, general(Vec::new()));
    }
    sections
}

fn is_form_group(field: &Field) -> bool {
    forms::form(field, forms::Position::TopLevel) == forms::Form::Group
}

/// A module's top-level settings as the sections of its page.
///
/// A top-level group (an object drawn as a form) is a section of its own.
/// A top-level setting that isn't a group joins the section its
/// `x-ck-section` names; settings naming the same words share one section,
/// titled with those words, in their `x-ck-order`. Settings that name no
/// section come first, under General. After General, groups and named
/// sections are placed together by `x-ck-order`, lowest first: a group by
/// its own order, a named section by the lowest order among its settings.
/// Sections with no order follow in the order the module serves them, a
/// named section counting at the place of its first setting. A named
/// section is never joined with a group of the same title, and a mark on a
/// group, or on a setting inside one, is ignored: the group already is a
/// section.
fn sections_by(fields: &[Field], is_group: impl Fn(&Field) -> bool) -> Vec<Section<'_>> {
    let mut loose = Vec::new();
    // The sections after General, each with its order and the place of the
    // setting it starts at.
    let mut placed: Vec<(Option<i64>, usize, Section<'_>)> = Vec::new();
    // A setting its module marks hidden is on no page and in no count or
    // search, and orders no section. The Spending Tracker's limits have
    // Settings' own Spending page, so they are left out here: one setting
    // has one place.
    let shown = fields
        .iter()
        .enumerate()
        .filter(|(_, field)| !dependencies::hidden(field))
        .filter(|(_, field)| field.pointer != crate::panes::spending::settings::ROOT);
    for (at, field) in shown {
        if is_group(field) {
            placed.push((field.order, at, group_section(field)));
            continue;
        }
        let Some(name) = field.section.as_deref() else {
            loose.push(field);
            continue;
        };
        let joined = placed
            .iter_mut()
            .find(|(_, _, section)| section.group.is_none() && section.title == name);
        match joined {
            Some((order, _, section)) => {
                section.fields.push(field);
                *order = match (*order, field.order) {
                    (Some(held), Some(own)) => Some(held.min(own)),
                    (held, own) => held.or(own),
                };
            }
            None => placed.push((field.order, at, named_section(name, field))),
        }
    }
    placed.sort_by_key(|(order, at, _)| (order.is_none(), *order, *at));
    let mut result = Vec::new();
    if !loose.is_empty() {
        result.push(general(loose));
    }
    result.extend(placed.into_iter().map(|(_, _, section)| section));
    result
}

fn group_section(field: &Field) -> Section<'_> {
    Section {
        key: field.pointer.clone(),
        title: label_of(field),
        help: field.description.as_deref(),
        group: Some(field),
        fields: field
            .children
            .iter()
            .filter(|field| !dependencies::hidden(field))
            .collect(),
    }
}

/// A section named by `x-ck-section`, begun by its first setting.
fn named_section<'a>(name: &str, first: &'a Field) -> Section<'a> {
    Section {
        key: format!("{NAMED_SECTION_KEY}{name}"),
        title: name.to_owned(),
        help: None,
        group: None,
        fields: vec![first],
    }
}

fn general(fields: Vec<&Field>) -> Section<'_> {
    Section {
        key: String::new(),
        title: "General".into(),
        help: None,
        group: None,
        fields,
    }
}

/// A key on a Settings page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// The Up arrow.
    Up,
    /// The Down arrow.
    Down,
    /// The Left arrow.
    Left,
    /// The Right arrow.
    Right,
    /// Return or Enter.
    Enter,
}

/// Moves the keyboard's row one step, within `count` rows.
pub fn step_row(row: Option<usize>, key: Key, count: usize) -> Option<usize> {
    if count == 0 {
        return None;
    }
    Some(match (row, key) {
        (None, _) => 0,
        (Some(row), Key::Up) => row.saturating_sub(1),
        (Some(row), _) => (row + 1).min(count - 1),
    })
}

/// Shows a value as text using the same number and JSON conventions as the daemon.
pub fn text_of(value: &Value) -> String {
    displayed(value)
}

/// A settings document can be listed before the module registers.
fn module_name(row: &ModuleRow) -> String {
    row.display_name
        .clone()
        .unwrap_or_else(|| module_own_name(&row.module_id))
}

/// The catalog names the module. Its settings document can still have an
/// older title such as “Broca” even when the app calls it “Model Runner”.
pub fn module_title(row: &ModuleRow, names: &ModuleNames) -> String {
    names
        .display_name(&row.module_id)
        .filter(|name| !name.trim().is_empty())
        .map_or_else(|| module_name(row), str::to_owned)
}

/// The module's id written as words for the settings list.
pub fn module_own_name(id: &str) -> String {
    rows::choice_name(&Value::from(id))
}

/// A module's state in a few words when it needs the person: changes
/// waiting, a file that can't be read, projects' files refused, or a module
/// not on CortexKit's settings. None when its approved settings are in
/// effect and nothing is wrong. `refused_projects` is how many projects'
/// settings for it Subconscious refused.
pub fn status_words(row: &ModuleRow, refused_projects: usize) -> Option<String> {
    if !row.gated {
        return Some("Not managed here yet".into());
    }
    Some(match &row.status {
        // The approved settings are in effect, but a file Subconscious
        // can't use still needs the person; the module's page says which.
        Status::Adopted | Status::FormattingOnly if row.file_error.is_some() => {
            "File can\u{2019}t be read".into()
        }
        Status::Adopted | Status::FormattingOnly if refused_projects == 1 => {
            "A project\u{2019}s settings refused".into()
        }
        Status::Adopted | Status::FormattingOnly if refused_projects > 1 => {
            format!("{refused_projects} projects\u{2019} settings refused")
        }
        Status::Adopted | Status::FormattingOnly => return None,
        Status::Ungated => "Not managed here yet".into(),
        Status::PendingProposal => "A change waiting".into(),
        Status::PendingActivation => "Applying".into(),
        Status::WriteBackBehind => "Its file differs".into(),
        Status::FailedDelivery => "Not applied".into(),
        Status::NeedsRereview => "Needs review".into(),
        // A state this app doesn't know yet. With a reason, Subconscious
        // reports a problem, such as a declaration it can't read, and the
        // module's page says the reason.
        Status::Other(_) if row.status_reason.is_some() => "Needs attention".into(),
        Status::Other(raw) => raw.clone(),
    })
}

/// How a refused file's setting is named: by its title where the schema
/// declares it, else by its key path without the leading slash. Whether
/// the module knows the setting at all comes with it.
fn refused_setting(schema: Option<&Schema>, pointer: &str) -> (String, bool) {
    let known = schema.and_then(|schema| editing::known_field(schema, pointer));
    let name = known
        .and_then(|field| field.title.clone())
        .unwrap_or_else(|| pointer.strip_prefix('/').unwrap_or(pointer).to_owned());
    (name, known.is_some())
}

/// The projects a refused file belongs to, by name: "trail-club", or "a
/// project" for one the project registry hasn't named yet.
fn project_names(projects: &[String], name_of: &dyn Fn(&str) -> Option<String>) -> String {
    let (named, unnamed): (Vec<_>, Vec<_>) = projects
        .iter()
        .map(|project| name_of(project))
        .partition(Option::is_some);
    let mut names: Vec<String> = named.into_iter().flatten().collect();
    match (names.is_empty(), unnamed.len()) {
        (_, 0) => {}
        (true, 1) => names.push("a project".into()),
        (true, n) => names.push(format!("{n} projects")),
        (false, 1) => names.push("another project".into()),
        (false, n) => names.push(format!("{n} other projects")),
    }
    names.join(", ")
}

/// Why Subconscious refused a module's settings file in some projects,
/// naming the projects (`projects`, already in words) and the setting at
/// fault. A refusal of one setting is put in the app's words for the
/// refusals it knows; a refusal of the whole file reads as Subconscious
/// said it.
pub fn refusal_words(group: &RefusedFiles, projects: &str, schema: Option<&Schema>) -> String {
    let file = match (group.layer.as_deref(), group.projects.len()) {
        (Some("workspace"), 1) => format!("The settings file of {projects}\u{2019}s workspace"),
        (Some("workspace"), _) => format!("The settings file of the workspace of {projects}"),
        _ => format!("The settings file for {projects}"),
    };
    let at = match &group.reason {
        RefusalReason::Setting(at) => at,
        RefusalReason::File(message) => return format!("{file} was refused: {message}."),
    };
    let (setting, known) = refused_setting(schema, at);
    match group.code.as_str() {
        "value_invalid" if known => {
            format!("{file} has a value for {setting} that isn\u{2019}t valid.")
        }
        "value_invalid" => {
            format!("{file} has a setting this module doesn\u{2019}t know: {setting}.")
        }
        "layer_forbidden" => format!("{file} sets {setting}, which can\u{2019}t be set there."),
        "bound_violated" => {
            format!("{file} sets {setting} outside the bounds your own settings give.")
        }
        other => format!("{file} was refused at {setting} ({other})."),
    }
}

/// A field's label: its title, or the last part of its path.
pub fn label_of(field: &Field) -> String {
    field.title.clone().unwrap_or_else(|| {
        field
            .pointer
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .replace("~1", "/")
            .replace("~0", "~")
    })
}

/// Where a value comes from, as a chip.
/// Where a value comes from. A setting no layer sets and with no default
/// has no source: it is not set, and the module uses what it does without
/// one (a catalog value, a built-in rule), so it never reads as a default.
pub fn source_label(source: Option<&str>) -> &str {
    match source {
        Some("default") => "Default",
        None => "Not set",
        Some("user") => "Your settings",
        Some("workspace") => "Workspace",
        Some("project") => "Project",
        Some(other) => other,
    }
}

pub use rows::apply_label;

/// A module's refused project files as a summary and grouped details.
pub struct ProjectRefusals {
    /// The note before the settings, if any project files were refused.
    pub summary: Option<String>,
    /// The notes below the settings, one per reason and file, each ending
    /// with the file's path where Subconscious names it.
    pub details: Vec<String>,
    /// Whether a refused project has no name yet, so the notes say "a
    /// project" until the project registry names it.
    pub unnamed: bool,
}

/// Groups projects that share a refused file and names each project with
/// `name_of`, which reads the project registry. One project's refusal is
/// said in full at the top; several are counted there and said at the end
/// of the page. The end of the page also says where each file is, so the
/// person can find it to fix it.
pub fn project_refusals(
    state: &SettingsState,
    module: &str,
    name_of: &dyn Fn(&str) -> Option<String>,
) -> ProjectRefusals {
    let refused = state
        .modules
        .as_ref()
        .and_then(|modules| modules.as_ref().ok())
        .map(|modules| modules.refused_files(module))
        .unwrap_or_default();
    let schema = read_schema(state, module);
    let words = |group: &RefusedFiles| {
        refusal_words(group, &project_names(&group.projects, name_of), schema)
    };
    let count: usize = refused.iter().map(|group| group.projects.len()).sum();
    let summary = match refused.as_slice() {
        [] => None,
        [only] if only.projects.len() == 1 => Some(words(only)),
        _ => Some(format!(
            "This module\u{2019}s settings were refused in {count} projects. The reasons are at the end of this page."
        )),
    };
    let details = refused
        .iter()
        .filter(|group| count > 1 || group.path.is_some())
        .map(|group| match &group.path {
            Some(path) => format!("{} File: {path}.", words(group)),
            None => words(group),
        })
        .collect();
    let unnamed = refused
        .iter()
        .flat_map(|group| &group.projects)
        .any(|project| name_of(project).is_none());
    ProjectRefusals {
        summary,
        details,
        unnamed,
    }
}

/// The module list or the note that stands in for it until it has answered.
pub fn module_list(state: &SettingsState) -> Result<&Modules, &str> {
    match &state.modules {
        Some(Ok(modules)) => Ok(modules),
        Some(Err(why)) => Err(why),
        None => Err(MODULES_READING),
    }
}

#[cfg(test)]
mod page_tests;

#[cfg(test)]
mod press_tests;

#[cfg(test)]
mod sections_tests;
pub use alfonso_wire::computer_permissions;
