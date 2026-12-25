//! Keyboard navigation and terminal display for the outline browser.
//!
//! The application owns the execution session. After the browser returns, even on failure,
//! call [`ardent_execution::Session::shutdown`] on the main thread. It waits for cleanup
//! and delivers any deferred termination signal. Report shutdown errors to the caller.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ardent_core::actions::SourceActions;
use ardent_core::commands::PropertyCommand;
use ardent_core::config::{BrowserPreferences, PropertyEditor};
use ardent_core::highlight::Highlight;
use ardent_core::outline::Outline;
use ardent_core::project_tags::TagHost;
use ardent_core::properties::{EditTarget, EditTargets, NodeProperties, Property, SaveResult};
use ardent_core::tags::{
    Members, PropertyDefinition, PropertyExpression, RequiredValueError, TagDefinitions,
};
use ardent_core::theme::Theme;
use ardent_execution::Job;
use ardent_source::BodyText;
#[cfg(test)]
use crossterm::event::KeyCode;

mod command_menu;
use command_menu::Menu;
mod commands;
mod property_commands;
pub use commands::{COMMAND_CATALOG, CommandEntry};
pub use property_commands::{CommandFuture, RunCommand};
mod create;
mod editor;
mod errors;
mod explorer;
mod input;
mod inspector;
mod instance_actions;
mod keymap;
mod message_bar;
use message_bar::Bar;
mod project_dialog;
mod render;
mod replacement_review;
mod single_file;
pub use single_file::{SettingsFile, SettingsScope, SingleFile, load_single_file, run_single_file};
mod settings;
mod startup;
mod tag_outline;
mod terminal;
mod text_viewer;
mod tree;
pub use tag_outline::TAG_CATALOG;
mod value_choices;
mod writes;

use editor::{PropertyCursor, PropertyList};
use explorer::Explorer;
use keymap::{Action, Keymap};
pub use project_dialog::{
    AgentFeedback, AgentPlan, AgentReply, AgentRequest, CommittedAgentEdit, ConversationTurn,
    HostedAgent, PlanStep, Speaker,
};
pub use startup::FormatWarmup;
pub use terminal::require_terminal;
use tree::{OpenRows, Tree};
pub use value_choices::{PropertyUses, ReferenceChoices};
pub type LoadPropertyCatalog = dyn Fn(&dyn Fn() -> bool) -> io::Result<BTreeMap<String, ardent_core::tags::PropertyChoice>>
    + Send
    + Sync;

pub type TagChoices = dyn Fn() -> io::Result<TagDefinitions> + Send + Sync;

/// Tracked source files and project diagnostics from one sync.
#[derive(Clone, Default)]
pub struct FileList {
    /// Project-relative source paths in ascending string order, each paired with its scan error, if any.
    /// The browser uses this order to find the selected file again after a refresh.
    pub files: Vec<(String, Option<String>)>,
    /// Project-wide errors and warnings for the message bar.
    pub messages: Vec<String>,
    /// Available release plugin updates and the command to install them.
    pub update_notice: Option<String>,
}

/// Colors and any diagnostic from loading the selected palette.
#[derive(Clone, Default)]
pub struct BrowserTheme {
    pub colors: Theme,
    pub diagnostic: Option<String>,
}

/// Project sync and theme reloads can finish independently.
pub enum BrowserUpdate {
    /// Open a source document in this terminal. Escape returns to the calling browser.
    OpenSingleFile(Box<SingleFile>),
    /// Activity reported by the initial sync before the explorer receives the file list.
    StartupStatus(String),
    Files(FileList),
    /// The initial sync completed. Each format owns the listed project-relative files.
    Startup {
        files: FileList,
        formats: FormatWarmup,
    },
    /// The startup worker finished one format, possibly with a diagnostic.
    Prepared {
        format: String,
        error: Option<String>,
    },
    Theme(BrowserTheme),
    /// A background read of the project tag catalog can now be displayed.
    TagCatalogReady,
    CommandCatalogReady,
}

impl FileList {
    fn file(&self, path: &str) -> Option<&(String, Option<String>)> {
        let index = self
            .files
            .binary_search_by(|(p, _)| p.as_str().cmp(path))
            .ok()?;
        self.files.get(index)
    }
}

/// Provider metadata and decoded fields for values visible in this document.
#[derive(Default)]
pub struct ValuePresentation {
    pub commands: BTreeMap<String, PropertyCommand>,
    pub run_command: Option<Arc<RunCommand>>,
    pub hint: String,
    pub fields: Vec<(String, bool)>,
    pub values: BTreeMap<String, BTreeMap<String, String>>,
}

/// A snapshot for browsing one tracked source file.
pub struct Document {
    /// Revision of the source and owning format used for action discovery and execution.
    pub action_revision: String,
    /// Sorted, disjoint syntax spans in these source bytes. An empty list displays plain text.
    pub highlights: Arc<[Highlight]>,
    /// Plugin properties keyed by node index in this outline.
    pub properties: Arc<NodeProperties>,
    /// Authored expressions for evaluated property rows, including expressions that failed.
    pub expressions: BTreeMap<(usize, usize), PropertyExpression>,
    /// Supplied String values whose text is empty, indexed by node and property row.
    pub empty_strings: BTreeSet<(usize, usize)>,
    /// Project errors have no node path, even when the owner has no instances.
    pub declaration_errors: Vec<String>,
    /// Failed checks keyed by node path and rule ID.
    pub invariant_failures: BTreeMap<(String, String), String>,
    /// One cause per invalid value or unsatisfied requirement, keyed by node and property row.
    pub property_errors: BTreeMap<(usize, usize), RequiredValueError>,
    pub tag_results: ardent_core::project_tags::TagResults,
    /// Local input by row. An explicit clear occupies a slot with no value.
    pub local_values: BTreeMap<(usize, usize), Option<ardent_core::view::FieldValue>>,
    /// Empty nodes the reader hides, unless needed to reach a visible descendant.
    pub hidden_empty_nodes: BTreeSet<usize>,
    /// Presentation-only names for outline rows.
    pub names: BTreeMap<usize, String>,
    /// The project tag view entry anchored at each node, when one exists.
    pub tag_entries: BTreeMap<usize, String>,
    /// Declarations authored directly on nodes with writable tag entries.
    pub local_members: BTreeMap<String, (usize, Members)>,
    /// Additional tags in assignment order.
    pub tags: BTreeMap<usize, Vec<String>>,
    /// Row identities. Stored rows carry their entry identity across refreshes.
    pub declarations: BTreeMap<(usize, usize), String>,
    /// Qualified property declarations bound to stored view rows.
    pub view_declarations: BTreeMap<String, String>,
    /// Tag declarations resolved for this file and its project.
    pub tag_definitions: TagDefinitions,
    /// Metadata for the declarations used in this document.
    pub property_definitions: BTreeMap<String, PropertyDefinition>,
    pub value_types: BTreeMap<String, ValuePresentation>,
    /// Supplies live targets when a reference picker opens or its document refreshes.
    pub reference_choices: ReferenceChoices,
    /// Loads tag names from every enabled package when an unrestricted tag picker opens.
    pub tag_choices: Option<Arc<TagChoices>>,
    /// Loads declarations from every enabled provider and anchored node for Add Property.
    pub property_catalog: Option<Arc<LoadPropertyCatalog>>,
    pub property_uses: PropertyUses,
    pub source_unsets: BTreeSet<(usize, String)>,
    /// Target paths marked orphaned by sync in view entries or project configuration.
    pub orphaned_references: Arc<BTreeSet<String>>,
    /// Formula and template diagnostics for this document revision.
    pub diagnostics: Vec<String>,
    /// Writable properties keyed by node index and property index in this document.
    pub edits: EditTargets,
    /// Nodes in document order, starting with the file node. Their byte ranges index [`Self::bytes`].
    pub outline: Outline,
    /// Source bytes whose content hash matches the structure stamp used to load the outline.
    pub bytes: Vec<u8>,
}

impl Document {
    fn read_only(outline: Outline, bytes: Vec<u8>) -> Self {
        Self {
            outline,
            tag_definitions: Default::default(),
            action_revision: Default::default(),
            reference_choices: Default::default(),
            tag_choices: None,
            property_catalog: None,
            property_uses: Default::default(),

            highlights: Default::default(),
            properties: Default::default(),
            expressions: Default::default(),
            declaration_errors: Vec::new(),
            invariant_failures: Default::default(),
            property_errors: Default::default(),
            tag_results: Default::default(),
            local_values: Default::default(),
            empty_strings: Default::default(),
            hidden_empty_nodes: Default::default(),
            names: Default::default(),
            tag_entries: Default::default(),
            local_members: Default::default(),
            tags: Default::default(),
            declarations: Default::default(),
            view_declarations: Default::default(),
            property_definitions: Default::default(),
            value_types: Default::default(),
            source_unsets: Default::default(),
            orphaned_references: Default::default(),
            diagnostics: Vec::new(),
            edits: Default::default(),
            bytes,
        }
    }

    fn property_template(&self, position: (usize, usize)) -> Option<&str> {
        match self.expressions.get(&position)? {
            PropertyExpression::Template(template)
            | PropertyExpression::ConditionalTemplate { template, .. } => Some(template),
            _ => None,
        }
    }

    fn node_label(&self, index: usize) -> &str {
        self.names
            .get(&index)
            .unwrap_or(&self.outline.nodes[index].label)
    }
}

struct SavedSelection {
    node: String,
    moved_rows: Option<OpenRows>,
    property: Option<(PropertyList, String)>,
}

struct Page {
    document: Document,
    source_only: bool,
    errors: Option<errors::ErrorOutline>,
    tree: Tree,
    inspected_actions: instance_actions::Cache,
    cursor: Option<PropertyCursor>,
    create: Option<Box<create::Draft>>,
    tag_input: Option<Box<tag_outline::TagInput>>,
    saved_selection: Option<SavedSelection>,
    added_property: Option<EditTarget>,
    reading: render::source::ReadingCursor,
    body_preview: Option<BodyText>,
    /// Offset in wrapped terminal rows within the selected node's source range.
    scroll: usize,
}

impl Page {
    fn new(document: Document) -> io::Result<Self> {
        let tree = Tree::new(&document.outline, &document.hidden_empty_nodes)?;
        Ok(Self {
            document,
            source_only: false,
            errors: None,
            tree,
            inspected_actions: Default::default(),
            cursor: None,
            create: None,
            tag_input: None,
            saved_selection: None,
            added_property: None,
            scroll: 0,
            reading: Default::default(),
            body_preview: None,
        })
    }

    fn properties(&self, node: usize) -> &[Property] {
        self.document
            .properties
            .get(&node)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    fn shows_inline(&self, node: usize, row: usize, property: &Property) -> bool {
        if !property.inline
            || !property.value.is_empty()
            || self.document.empty_strings.contains(&(node, row))
        {
            return property.inline;
        }
        let Some(key) = self.document.declarations.get(&(node, row)) else {
            return true;
        };
        let key = self.document.declaration_for_row(key);
        if key == "system.node.content"
            && let Some(show) = self
                .document
                .tag_definitions
                .content_visibility_for(&self.document.outline.nodes[node].type_tag)
        {
            return show;
        }
        let definition = self.document.definition(key);
        let definitions = &self.document.tag_definitions;
        definition
            .as_ref()
            .and_then(|d| d.show_when_empty)
            .unwrap_or_else(|| {
                let kind = definition.and_then(|d| d.kind());
                definitions.show_when_empty(definitions.property_base(kind))
            })
    }

    fn property_rows(
        &self,
        node: usize,
        list: PropertyList,
    ) -> impl Iterator<Item = (usize, &Property)> {
        let rows = if list == PropertyList::Modal || self.tree.properties_open(node) {
            self.properties(node)
        } else {
            &[]
        };
        rows.iter().enumerate().filter(move |(row, property)| {
            list == PropertyList::Modal || self.shows_inline(node, *row, property)
        })
    }

    fn restore(&mut self, mut previous: Self) {
        if previous.source_only {
            self.restrict_to_source();
        }
        self.tree.restore(
            &self.document.outline,
            &previous.tree,
            &previous.document.outline,
        );
        if let Some(old) = previous.errors.take() {
            self.errors = errors::ErrorOutline::new(self, Some(old));
            self.reset_reading();
        } else {
            self.restore_reading(&mut previous);
        }
        if self.restore_missing_catalog_property(&mut previous) {
            return;
        }
        let node = &self.document.outline.nodes[self.tree.selected];
        let old = &previous.document.outline.nodes[previous.tree.selected];
        if node.path == old.path {
            self.inspected_actions
                .restore_display(&mut previous.inspected_actions, &self.document);
            self.create = previous.create.take();
            self.tag_input = previous.tag_input.take();
            self.restore_cursor(&mut previous);
        } else if previous
            .cursor
            .as_ref()
            .is_some_and(|c| c.list == PropertyList::Node || c.saving_name())
            && previous.recovering_source_edit()
        {
            self.cursor = previous.cursor.take();
        } else if previous.create.is_some() {
            self.document
                .diagnostics
                .push("Draft closed because the selected parent is no longer available.".into());
        } else if previous.cursor.is_some() {
            self.cursor = Some(PropertyCursor {
                error: Some("The selected node is no longer available.".into()),
                ..PropertyCursor::default()
            });
        }
        if let Some(saved) = previous.saved_selection.take() {
            self.select_saved(saved);
        }
        if let Some(target) = previous.added_property.take() {
            self.select_added_declaration(&target);
        }
    }

    fn select_created(&mut self, path: String) {
        self.select_saved(SavedSelection {
            node: path,
            moved_rows: None,
            property: None,
        });
    }

    fn select_saved(&mut self, saved: SavedSelection) {
        if let Some(rows) = &saved.moved_rows {
            rows.apply(&mut self.tree, &self.document.outline);
        }
        if saved.property.is_none() {
            self.tree
                .show_hidden_target(&self.document.outline, &saved.node);
        }
        if !self.tree.reveal(&self.document.outline, &saved.node) {
            self.saved_selection = Some(saved);
            return;
        }
        self.saved_selection = None;
        self.reset_reading();
        if let Some((list, key)) = saved.property {
            self.select_saved_property(list, &key);
        }
    }
}

enum Screen {
    Outline(Page),
    /// Keep the last good page for navigation recovery. Only the diagnostic is displayed.
    Unavailable {
        message: String,
        scroll: usize,
        previous: Option<Page>,
    },
}

struct OpenFile {
    path: String,
    screen: Screen,
}

impl Screen {
    fn diagnostics(&self) -> &[String] {
        match self {
            Self::Outline(page) => &page.document.diagnostics,
            Self::Unavailable { message, .. } => std::slice::from_ref(message),
        }
    }

    fn load(
        path: &str,
        error: Option<&str>,
        load: &impl Fn(&str) -> io::Result<Document>,
        previous: Option<Self>,
        page: fn(Document) -> io::Result<Page>,
    ) -> Self {
        let result = match error {
            Some(message) => Err(message.to_owned()),
            None => match load(path) {
                Err(err) if terminal::loading(&err) => {
                    return previous.unwrap_or_else(|| Screen::Unavailable {
                        message: err.to_string(),
                        scroll: 0,
                        previous: None,
                    });
                }
                result => result.and_then(page).map_err(|err| err.to_string()),
            },
        };
        let previous = match previous {
            Some(Screen::Unavailable {
                message,
                scroll,
                previous,
            }) => {
                if result.as_ref().err() == Some(&message) {
                    return Screen::Unavailable {
                        message,
                        scroll,
                        previous,
                    };
                }
                previous
            }
            Some(Screen::Outline(page)) => Some(page),
            None => None,
        };
        match result {
            Ok(mut page) => {
                if let Some(previous) = previous {
                    page.restore(previous);
                }
                Screen::Outline(page)
            }
            Err(message) => Screen::Unavailable {
                message,
                scroll: 0,
                previous,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Focus {
    Explorer,
    Outline,
    Source,
}

struct Browser {
    loader: Option<Arc<terminal::Loader>>,
    command_menu: Option<Menu>,
    property_command: Option<property_commands::Running>,
    inspect_source: Option<Arc<single_file::Inspect>>,
    pending_file: Option<single_file::EmbeddedFile>,
    settings_scope: Option<SettingsScope>,
    open_settings: Option<Arc<single_file::OpenSettings>>,
    opening_settings: Option<single_file::OpeningSettings>,
    opening_file: Option<Job<io::Result<SingleFile>>>,
    theme: BrowserTheme,
    list: FileList,
    startup: Option<FormatWarmup>,
    explorer: Explorer,
    /// The reader can move the explorer cursor while keeping another file open.
    opened: Option<OpenFile>,
    before_catalog: Option<(Focus, Option<OpenFile>)>,
    pending_catalog: Option<tag_outline::PendingCatalog>,
    focus: Focus,
    last_right: Focus,
    minimized: Option<Focus>,
    show_key_hints: bool,
    keymap: Keymap,
    keymap_error: Option<String>,
    property_editor: PropertyEditor,
    message_hold: Duration,
    dropdown_visible_rows: u16,
    confirmation: Option<(String, Instant)>,
    closed_draft_message: Option<String>,
    tag_host: Option<Arc<Mutex<Box<dyn TagHost + Send>>>>,
    pending_tag: Option<tag_outline::PendingTag>,
    actions: Option<Arc<Mutex<dyn SourceActions + Send>>>,
    agent: Option<Arc<dyn HostedAgent>>,
    dialog: Option<project_dialog::Dialog>,
    text_viewer: Option<text_viewer::TextViewer>,
    background_dialog: Option<project_dialog::Dialog>,
    conversation: Vec<ConversationTurn>,
    bar: Option<Bar>,
    cancelled_dialogs: project_dialog::CancelledWorkers,
    pending_action: Option<create::Pending>,
    inspector_worker: Option<instance_actions::Discovery>,
    refresh_failures: BTreeMap<String, create::RefreshFailure>,
    diagnostic_scroll: usize,
}

impl Browser {
    fn new(list: FileList) -> Self {
        Self {
            command_menu: None,
            property_command: None,
            loader: None,
            inspect_source: None,
            pending_file: None,
            settings_scope: None,
            open_settings: None,
            opening_settings: None,
            opening_file: None,
            theme: BrowserTheme::default(),
            explorer: Explorer::new(&list.files),
            list,
            startup: None,
            opened: None,
            before_catalog: None,
            pending_catalog: None,
            focus: Focus::Explorer,
            last_right: Focus::Outline,
            minimized: None,
            show_key_hints: false,
            keymap: Keymap::default(),
            keymap_error: None,
            property_editor: PropertyEditor::Standard,
            dropdown_visible_rows: BrowserPreferences::default().dropdown_visible_rows.get(),
            message_hold: Duration::from_millis(BrowserPreferences::default().message_hold_ms),
            confirmation: None,
            closed_draft_message: None,
            tag_host: None,
            pending_tag: None,
            actions: None,
            agent: None,
            dialog: None,
            text_viewer: None,
            background_dialog: None,
            conversation: Vec::new(),
            bar: None,
            cancelled_dialogs: Default::default(),
            pending_action: None,
            inspector_worker: None,
            refresh_failures: BTreeMap::new(),
            diagnostic_scroll: 0,
        }
    }

    fn watched_path(&self) -> Option<&str> {
        if self.reading_tag_choices() {
            Some(TAG_CATALOG)
        } else {
            self.open_path()
        }
    }

    fn open_path(&self) -> Option<&str> {
        self.opened.as_ref().map(|file| file.path.as_str())
    }

    fn screen(&self) -> Option<&Screen> {
        self.opened.as_ref().map(|file| &file.screen)
    }

    fn close(&mut self) {
        self.dismiss_menu();
        self.bar = None;
        self.cancel_pending_open();
        self.diagnostic_scroll = 0;
        self.opened = None;
        self.before_catalog = None;
        self.pending_catalog = None;
        self.last_right = Focus::Outline;
        self.minimized = None;
        self.focus = Focus::Explorer;
    }

    fn expire_confirmation(&mut self, now: Instant) -> bool {
        self.confirmation
            .take_if(|(_, since)| now.duration_since(*since) >= self.message_hold)
            .is_some()
    }

    fn messages(&self) -> impl Iterator<Item = &str> {
        self.closed_draft_message
            .iter()
            .chain(&self.keymap_error)
            .chain(&self.theme.diagnostic)
            .chain(&self.list.messages)
            .chain(self.screen().map(Screen::diagnostics).unwrap_or_default())
            .map(String::as_str)
            .chain(
                self.screen()
                    .into_iter()
                    .filter_map(|screen| match screen {
                        Screen::Outline(page) => {
                            let selected = &page.document.outline.nodes[page.tree.selected].path;
                            let inspected = page
                                .cursor
                                .as_ref()
                                .and_then(|cursor| cursor.inspected_node());
                            Some(
                                page.inspected_actions
                                    .diagnostics(inspected.unwrap_or(selected)),
                            )
                        }
                        Screen::Unavailable { .. } => None,
                    })
                    .flatten(),
            )
    }

    fn apply(
        &mut self,
        update: BrowserUpdate,
        load: &impl Fn(&str) -> io::Result<Document>,
    ) -> Vec<crossterm::event::KeyEvent> {
        match update {
            BrowserUpdate::OpenSingleFile(file) => {
                self.cancel_settings();
                self.pending_file = Some(single_file::EmbeddedFile::Source(file))
            }
            BrowserUpdate::StartupStatus(message) => {
                if let Some(startup) = &mut self.startup {
                    startup.sync_status = Some(message);
                }
            }
            BrowserUpdate::Startup { files, formats } => {
                self.startup = formats.pending();
                self.refresh(files, load);
            }
            BrowserUpdate::Prepared { format, error } => self.format_prepared(&format, error, load),
            BrowserUpdate::Files(files) => self.refresh(files, load),
            BrowserUpdate::TagCatalogReady => return self.tag_catalog_ready(load),
            BrowserUpdate::CommandCatalogReady => {
                if self
                    .opened
                    .as_ref()
                    .is_some_and(|f| f.path == COMMAND_CATALOG)
                    && let Some(file) = self.opened.take()
                {
                    self.reload(file, None, load);
                }
            }
            BrowserUpdate::Theme(theme) => {
                if self.theme.diagnostic != theme.diagnostic {
                    self.diagnostic_scroll = 0;
                }
                self.theme = theme;
            }
        }
        Vec::new()
    }

    fn refresh(&mut self, list: FileList, load: &impl Fn(&str) -> io::Result<Document>) {
        if self.list.messages != list.messages || self.list.update_notice != list.update_notice {
            self.diagnostic_scroll = 0;
        }
        if self
            .list
            .files
            .iter()
            .map(|(path, _)| path)
            .ne(list.files.iter().map(|(path, _)| path))
        {
            self.explorer.refresh(&list.files);
        }
        self.list = list;
        if self.settings_scope.is_some() {
            return;
        }
        if let Some(file) = self.opened.take() {
            if matches!(file.path.as_str(), TAG_CATALOG | COMMAND_CATALOG) {
                self.reload(file, None, load);
                return;
            }
            match self.list.file(&file.path) {
                Some((_, error)) => {
                    let error = error.clone();
                    self.reload(file, error.as_deref(), load);
                }
                None => {
                    let page = match file.screen {
                        Screen::Outline(page) => Some(page),
                        Screen::Unavailable { previous, .. } => previous,
                    };
                    if self.bar.is_some()
                        || page.is_some_and(|p| {
                            p.create.is_some() || p.cursor.is_some_and(|c| c.draft.is_some())
                        })
                    {
                        self.closed_draft_message = Some(format!(
                            "Draft closed because {} is no longer tracked.",
                            file.path
                        ));
                        self.diagnostic_scroll = 0;
                    }
                    self.close();
                }
            }
        }
    }

    fn reload(
        &mut self,
        mut file: OpenFile,
        error: Option<&str>,
        load: &impl Fn(&str) -> io::Result<Document>,
    ) {
        let previous_diagnostics = if self.diagnostic_scroll > 0 {
            Some(file.screen.diagnostics().to_vec())
        } else {
            None
        };
        let page = if self.settings_scope.is_some() {
            Page::settings
        } else {
            Page::new
        };
        file.screen = Screen::load(&file.path, error, load, Some(file.screen), page);
        if previous_diagnostics.is_some_and(|old| old != file.screen.diagnostics()) {
            self.diagnostic_scroll = 0;
        }
        if matches!(file.screen, Screen::Unavailable { .. }) {
            if self.focus == Focus::Source {
                self.focus = Focus::Outline;
            }
            self.last_right = Focus::Outline;
            self.minimized = None;
        }
        self.opened = Some(file);
        self.refresh_menu();
    }

    fn enter(&mut self, load: &impl Fn(&str) -> io::Result<Document>) {
        let Some(entry) = self.explorer.selected_entry() else {
            return;
        };
        if entry.directory {
            self.explorer.navigate(Action::Open);
            return;
        }
        let selected = entry.path.clone();
        self.cancel_settings();
        if let Some((path, error)) = self.list.file(&selected) {
            if error.is_none()
                && self
                    .startup
                    .as_mut()
                    .is_some_and(|startup| startup.defer(path))
            {
                return;
            }
            self.closed_draft_message = None;
            self.diagnostic_scroll = 0;
            self.before_catalog = None;
            self.pending_catalog = None;
            self.opened = Some(OpenFile {
                path: path.clone(),
                screen: Screen::load(path, error.as_deref(), load, None, Page::new),
            });
            self.focus = Focus::Outline;
            self.last_right = Focus::Outline;
            self.minimized = None;
        }
    }

    fn resized(&mut self) {
        self.diagnostic_scroll = 0;
        if let Some(file) = &mut self.opened {
            if let Some(failure) = self.refresh_failures.get_mut(&file.path) {
                failure.scroll = 0;
            }
            match &mut file.screen {
                Screen::Outline(page) => {
                    if let Some(draft) = &mut page.create {
                        draft.status_scroll = 0;
                    }
                    if let Some(cursor) = &mut page.cursor {
                        cursor.error_scroll = 0;
                        cursor.value.scroll = 0;
                    }
                }
                Screen::Unavailable { scroll, .. } => *scroll = 0,
            }
        }
    }
}

/// Opens the directory explorer on an interactive terminal using the result of the initial sync.
///
/// `load` receives a project-relative path when the reader opens a file or a refresh reloads it.
/// Supply a [`Document`] from the same source revision as its structure. The message bar reports load errors
/// while the reader continues to navigate the explorer.
///
/// The event loop passes the open source path to `refresh`, including while a scan error is
/// displayed or the explorer has focus. A closed document passes `None`. Return `Ok(None)` promptly while idle and
/// a [`BrowserUpdate`] when a sync finishes, settings fail to load, or the active palette changes.
///
/// # Errors
///
/// Returns an error if the terminal cannot be used or `refresh` fails.
pub fn run(
    list: FileList,
    theme: BrowserTheme,
    load: impl Fn(&str) -> io::Result<Document>,
    refresh: impl FnMut(Option<&str>) -> io::Result<Option<BrowserUpdate>>,
) -> io::Result<()> {
    run_with_edits(list, theme, load, refresh, |_, _, _| {
        Err(io::Error::other("property editing unavailable").into())
    })
}

/// Runs the save callback on a worker while the terminal handles input and refreshes. The callback's
/// last argument tells it whether the draft is still active. Check it while waiting and before publishing.
/// Return the new node path if it changed. After publication, report the failed step so the browser
/// can retry it without submitting the edit again.
///
/// # Errors
///
/// Returns terminal and refresh errors as in [`run`]. The browser shows save errors in the message bar.
/// After restoring the terminal, it returns any unread write errors. A failed sync can follow a committed edit.
pub fn run_with_edits(
    list: FileList,
    theme: BrowserTheme,
    load: impl Fn(&str) -> io::Result<Document>,
    refresh: impl FnMut(Option<&str>) -> io::Result<Option<BrowserUpdate>>,
    save: impl Fn(&EditTarget, &str, &dyn Fn() -> bool) -> SaveResult + Send + Sync + 'static,
) -> io::Result<()> {
    run_configured(
        list,
        theme,
        Ok(BrowserPreferences::default()),
        load,
        refresh,
        save,
    )
}

/// Opens the browser with personal navigation and editing preferences. Invalid preferences
/// produce a visible diagnostic and leave the built-in controls available.
///
/// # Errors
///
/// Returns terminal, refresh and unread write errors as in [`run_with_edits`].
pub fn run_configured(
    list: FileList,
    theme: BrowserTheme,
    preferences: Result<BrowserPreferences, String>,
    load: impl Fn(&str) -> io::Result<Document>,
    refresh: impl FnMut(Option<&str>) -> io::Result<Option<BrowserUpdate>>,
    save: impl Fn(&EditTarget, &str, &dyn Fn() -> bool) -> SaveResult + Send + Sync + 'static,
) -> io::Result<()> {
    terminal::run(configured(list, theme, preferences), load, refresh, save)
}

/// Opens the configured browser with source actions. Pass `None` while the first sync is in progress.
///
/// # Errors
///
/// Returns terminal, refresh and unread write errors as in [`run_with_edits`].
/// The message bar reports rejected insertions.
pub fn run_with_actions(
    list: impl Into<Option<FileList>>,
    theme: BrowserTheme,
    preferences: Result<BrowserPreferences, String>,
    load: impl Fn(&str) -> io::Result<Document>,
    refresh: impl FnMut(Option<&str>) -> io::Result<Option<BrowserUpdate>>,
    save: impl Fn(&EditTarget, &str, &dyn Fn() -> bool) -> SaveResult + Send + Sync + 'static,
    actions: impl SourceActions + Send + 'static,
) -> io::Result<()> {
    let browser = action_browser(list.into(), theme, preferences, actions);
    terminal::run(browser, load, refresh, save)
}

/// Opens the project browser with a hosted agent and the same actions used by the outline.
///
/// # Errors
///
/// Returns terminal, refresh and unread write errors as in [`run_with_edits`].
/// An approved plan can complete some steps before a later step fails.
pub fn run_with_agent(
    list: impl Into<Option<FileList>>,
    theme: BrowserTheme,
    preferences: Result<BrowserPreferences, String>,
    load: impl Fn(&str) -> io::Result<Document> + Send + Sync + 'static,
    refresh: impl FnMut(Option<&str>) -> io::Result<Option<BrowserUpdate>>,
    save: impl Fn(&EditTarget, &str, &dyn Fn() -> bool) -> SaveResult + Send + Sync + 'static,
    services: (
        impl SourceActions + Send + 'static,
        impl HostedAgent + 'static,
        impl Fn(SettingsScope) -> io::Result<SettingsFile> + Send + Sync + 'static,
    ),
) -> io::Result<()> {
    let (actions, agent, open_settings) = services;
    let mut browser = action_browser(list.into(), theme, preferences, actions);
    browser.agent = Some(Arc::new(agent));
    browser.open_settings = Some(Arc::new(open_settings));
    let load = Arc::new(load);
    browser.loader = Some(load.clone());
    terminal::run(browser, move |path| load(path), refresh, save)
}

fn action_browser(
    list: Option<FileList>,
    theme: BrowserTheme,
    preferences: Result<BrowserPreferences, String>,
    actions: impl SourceActions + Send + 'static,
) -> Browser {
    let discovering = list.is_none();
    let mut browser = configured(list.unwrap_or_default(), theme, preferences);
    if discovering {
        browser.startup = Some(FormatWarmup::default());
    }
    browser.tag_host = actions
        .project_tags()
        .map(|host| Arc::new(Mutex::new(host)));
    browser.actions = Some(Arc::new(Mutex::new(actions)));
    browser
}

/// Check that a browser preference record defines valid keyboard bindings.
pub fn validate_keymap(preferences: &BrowserPreferences) -> Result<(), String> {
    Keymap::new(preferences)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

fn configured(
    list: FileList,
    theme: BrowserTheme,
    preferences: Result<BrowserPreferences, String>,
) -> Browser {
    let mut browser = Browser::new(list);
    browser.theme = theme;
    match preferences.and_then(|prefs| {
        Keymap::new(&prefs)
            .map(|map| (map, prefs))
            .map_err(|err| err.to_string())
    }) {
        Ok((map, prefs)) => {
            browser.keymap = map;
            browser.property_editor = prefs.property_editor;
            browser.dropdown_visible_rows = prefs.dropdown_visible_rows.get();
            browser.message_hold = Duration::from_millis(prefs.message_hold_ms);
        }
        Err(error) => browser.keymap_error = Some(error),
    }
    browser
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::snapshot;
    use ardent_core::outline::ScannedNode;

    pub(super) fn files(error: Option<&str>) -> FileList {
        FileList {
            files: vec![("notes.md".into(), error.map(str::to_owned))],
            messages: Vec::new(),
            update_notice: None,
        }
    }

    fn document(_: &str) -> io::Result<Document> {
        let text: String = (0..30).map(|n| format!("line {n}\n")).collect();
        let entry = ScannedNode {
            kind: "paragraph".into(),
            declared_name: false,
            label: "passage".into(),
            range: 0..text.len(),
            label_ranges: vec![],
            children: vec![],
        };
        Ok(scanned_document("markdown", "notes.md", text, &[entry]))
    }

    pub(super) fn scanned_document(
        format: &str,
        file: &str,
        text: String,
        entries: &[ScannedNode],
    ) -> Document {
        Document {
            action_revision: format!("fixture:{format}:{text}"),
            hidden_empty_nodes: Default::default(),
            names: Default::default(),
            tag_entries: Default::default(),
            local_members: Default::default(),
            tags: Default::default(),
            declarations: Default::default(),
            tag_definitions: Default::default(),
            view_declarations: Default::default(),
            expressions: Default::default(),
            declaration_errors: Vec::new(),
            invariant_failures: Default::default(),
            property_errors: Default::default(),
            tag_results: Default::default(),
            local_values: Default::default(),
            empty_strings: Default::default(),
            property_definitions: Default::default(),
            value_types: Default::default(),
            reference_choices: Default::default(),
            tag_choices: None,
            property_catalog: None,
            property_uses: Default::default(),
            source_unsets: Default::default(),
            orphaned_references: Default::default(),
            diagnostics: Vec::new(),
            edits: Default::default(),
            properties: Default::default(),
            highlights: Default::default(),
            outline: Outline::build(format, file, text.as_bytes(), entries),
            bytes: text.into_bytes(),
        }
    }

    pub(super) fn add_edit_action(doc: &mut Document, node: usize, action: &str) {
        let rows = Arc::make_mut(&mut doc.properties).entry(node).or_default();
        let row = rows.len();
        rows.push(Property {
            name: "edit-action".into(),
            value: action.into(),
            inline: false,
        });
        doc.declarations
            .insert((node, row), "system.node.edit-action".into());
    }

    pub(super) fn editing_document(value: &str) -> io::Result<Document> {
        let mut doc = document("notes.md")?;
        let props = [
            ("hidden", "", false),
            ("checked", "false", true),
            ("deadline", value, true),
        ]
        .map(|(name, value, inline)| Property {
            name: name.into(),
            value: value.into(),
            inline,
        });
        doc.properties = Arc::new(NodeProperties::from([(1, props.into())]));
        doc.edits.insert(
            (1, 2),
            EditTarget {
                kind: ardent_core::properties::EditKind::Stored,
                file: "notes.md".into(),
                node: doc.outline.nodes[1].path.clone(),
                plugin: "markdown-task".into(),
                entry: "abc".into(),
                field: "deadline".into(),
                row_name: "deadline".into(),
                original: value.into(),
            },
        );
        Ok(doc)
    }

    fn edit_key(
        browser: &mut Browser,
        key: KeyCode,
        load: &impl Fn(&str) -> io::Result<Document>,
        save: &impl Fn(&EditTarget, &str) -> io::Result<()>,
    ) -> bool {
        let handled = browser.edit_key(key, |target, draft, _| {
            let (tx, rx) = std::sync::mpsc::channel();
            tx.send(save(target, draft).map(|()| None).map_err(Into::into))
                .expect("receiver is still open");
            Ok(rx)
        });
        browser.poll_save(load);
        handled
    }

    #[test]
    fn closing_a_draft_retains_the_save_result_until_after_terminal_cleanup() {
        use crate::render::Paging;
        use KeyCode::{Char, Down, Enter, Tab};
        use ardent_core::properties::SaveError;

        let result = crate::writes::run(|| {
            let load = |_: &str| editing_document("original");
            let mut browser = Browser::new(files(None));
            browser.enter(&load);
            for key in [Down, Tab, Down, Char('e')] {
                browser.key(key, 4, false, &load);
            }
            let (sender, receiver) = std::sync::mpsc::channel();
            browser.handle_key(Enter.into(), &Paging::default(), &load, |_, _, _| {
                Ok(receiver)
            });
            drop(browser);
            sender
                .send(Err(SaveError::Sync {
                    node_path: "notes.md#saved".into(),
                    error: "disk full".into(),
                }))
                .expect("session still owns the result");
            Ok(())
        });
        let message = result.expect_err("failed sync").to_string();
        assert!(message.contains("notes.md#saved") && message.contains("disk full"));
        assert!(message.contains("ardent sync") && !message.contains("Press Enter"));
    }

    #[test]
    fn unavailable_document_after_save_keeps_its_diagnostic_reachable() {
        use crate::render::Paging;
        use KeyCode::{Char, Down, Enter};
        use crossterm::event::{KeyEvent, KeyModifiers};
        let load = |_: &str| editing_document("original");
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        for key in [Down, KeyCode::Tab, Down, Char('e')] {
            browser.key(key, 4, false, &load);
        }
        let (sender, receiver) = std::sync::mpsc::channel();
        browser.handle_key(
            KeyEvent::from(Enter),
            &Paging::default(),
            &load,
            |_, _, _| Ok(receiver),
        );
        let focus = |browser: &mut Browser, key| {
            browser.handle_key(
                KeyEvent::new(Char(key), KeyModifiers::CONTROL),
                &Paging::default(),
                &load,
                |_, _, _| Err(io::Error::other("unexpected save")),
            );
        };
        focus(&mut browser, 'j');
        assert_eq!(browser.focus, Focus::Source);
        sender.send(Ok(None)).expect("pending save");
        browser.poll_save(&|_| Err(io::Error::other("source unavailable")));
        assert_eq!(browser.focus, Focus::Outline);
        focus(&mut browser, 'h');
        focus(&mut browser, 'l');
        assert_eq!(browser.focus, Focus::Outline);
        assert!(
            render::snapshot(&browser, 50, 16)
                .0
                .iter()
                .any(|line| line.contains("source unavailable"))
        );
    }

    #[test]
    fn edit_existing_value_rejects_corrects_and_reloads_on_the_same_row() -> io::Result<()> {
        use KeyCode::*;
        use std::cell::RefCell;

        let value = RefCell::new(String::from("2026-02-20"));
        let load = |_: &str| editing_document(&value.borrow());
        let save = |target: &EditTarget, text: &str| {
            assert_eq!(target.original, "2026-02-20");
            if text != "2026-02-21" {
                return Err(io::Error::other("invalid date"));
            }
            text.clone_into(&mut value.borrow_mut());
            Ok(())
        };
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        browser.key(Down, 4, false, &load);
        browser.key(Tab, 4, false, &load);
        let press = |browser: &mut Browser, key| assert!(edit_key(browser, key, &load, &save));
        press(&mut browser, Char('e'));
        press(&mut browser, Char('e'));
        assert!(!browser.typing());
        {
            use ratatui::{Terminal, backend::TestBackend, style::Color};
            let mut terminal = Terminal::new(TestBackend::new(48, 20)).expect("in-memory terminal");
            terminal
                .draw(|frame| {
                    render::draw(frame, &browser);
                })
                .expect("in-memory render");
            let buffer = terminal.backend().buffer();
            let color = |label: &str| {
                (0..20).find_map(|y| {
                    let text: String = (0..48).map(|x| buffer[(x, y)].symbol()).collect();
                    text.contains(label)
                        .then(|| {
                            (0..48)
                                .find(|&x| buffer[(x, y)].symbol() == "⚬")
                                .map(|x| buffer[(x, y)].fg)
                        })
                        .flatten()
                })
            };
            assert_eq!(color("checked"), Some(Color::DarkGray));
            assert_eq!(color("deadline"), Some(Color::Reset));
        }
        press(&mut browser, Down);
        press(&mut browser, Char('e'));
        press(&mut browser, Backspace);
        press(&mut browser, Char('q'));
        press(&mut browser, Enter);
        assert_eq!(value.borrow().as_str(), "2026-02-20");
        assert!(
            snapshot(&browser, 48, 12)
                .0
                .iter()
                .any(|row| row.contains("invalid date"))
        );
        browser.refresh(files(None), &load);
        assert!(browser.typing());
        press(&mut browser, Left);
        press(&mut browser, Delete);
        press(&mut browser, Char('1'));
        press(&mut browser, Enter);
        assert_eq!(value.borrow().as_str(), "2026-02-21");
        let rows = snapshot(&browser, 48, 16).0;
        assert!(
            rows.iter()
                .any(|row| row.contains("│>") && row.contains("deadline: 2026-02-21"))
        );
        press(&mut browser, Char('e'));
        press(&mut browser, Home);
        press(&mut browser, Char('x'));
        press(&mut browser, Esc);
        assert!(!browser.typing());
        assert_eq!(browser.property_cursor().map(|c| c.row), Some(1));
        press(&mut browser, Esc);
        assert!(browser.property_cursor().is_none());
        assert_eq!(browser.open_path(), Some("notes.md"));
        assert!(
            snapshot(&browser, 48, 16)
                .0
                .iter()
                .any(|row| row.contains("deadline: 2026-02-21"))
        );
        Ok(())
    }

    #[test]
    fn edit_requires_an_inline_row_and_keeps_outline_keys_active() {
        use KeyCode::{Char, Down, Enter, Tab, Up};

        let load = |path: &str| {
            let mut doc = document(path)?;
            doc.properties = Arc::new(NodeProperties::from([(
                1,
                vec![Property {
                    name: "hidden".into(),
                    value: "value".into(),
                    inline: false,
                }],
            )]));
            Ok(doc)
        };
        let mut browser = Browser::new(files(None));
        browser.key(Enter, 4, false, &load);
        for (node, key) in [(0, Down), (1, Up)] {
            for open in [false, true] {
                if open {
                    browser.key(Tab, 4, false, &load);
                }
                browser.key(Char('e'), 4, false, &load);
                assert!(browser.property_cursor().is_none());
                assert!(
                    matches!(browser.screen(), Some(Screen::Outline(page)) if page.tree.selected == node && page.tree.properties_open(node) == open)
                );
            }
            browser.key(key, 4, false, &load);
        }
        assert!(matches!(browser.screen(), Some(Screen::Outline(page)) if page.tree.selected == 0));
    }

    #[test]
    fn refresh_leaves_property_mode_when_the_last_read_only_row_disappears() {
        use KeyCode::{Down, Up};

        let load = |_: &str| editing_document("old");
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        browser.key(Down, 4, false, &load);
        browser.key(KeyCode::Tab, 4, false, &load);
        assert!(browser.property_cursor().is_some());
        browser.refresh(files(None), &document);
        assert!(browser.property_cursor().is_none());
        browser.key(Up, 4, false, &load);
        assert!(matches!(browser.screen(), Some(Screen::Outline(page)) if page.tree.selected == 0));
    }

    #[test]
    fn editing_stays_on_an_existing_row_through_refresh() {
        use KeyCode::*;

        let load = |_: &str| editing_document("old");
        let save = |_: &EditTarget, _: &str| Err(io::Error::other("unexpected save"));
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        browser.key(Down, 4, false, &load);
        browser.key(Tab, 4, false, &load);
        for key in [Down, Char('e'), Char('x')] {
            assert!(edit_key(&mut browser, key, &load, &save));
        }
        let reordered = |_: &str| {
            let mut doc = editing_document("other")?;
            let rows = Arc::make_mut(&mut doc.properties)
                .get_mut(&1)
                .expect("test rows");
            rows.swap(1, 2);
            let target = doc.edits.remove(&(1, 2)).expect("writable row");
            doc.edits.insert((1, 1), target);
            Ok(doc)
        };
        browser.refresh(files(None), &reordered);
        let cursor = browser.property_cursor().expect("property mode");
        assert_eq!(cursor.row, 0);
        assert_eq!(cursor.draft.as_ref().map(|d| d.text.as_str()), Some("oldx"));
        browser.refresh(files(None), &document);
        assert!(!browser.typing());
        assert!(browser.property_cursor().is_some_and(|c| c.error.is_some()));
    }

    #[test]
    fn a_removed_node_discards_its_draft_and_shows_the_reason_on_the_file_node() {
        use KeyCode::*;
        use std::cell::Cell;

        let load = |_: &str| editing_document("old");
        let saves = Cell::new(0);
        let save = |_: &EditTarget, _: &str| {
            saves.set(saves.get() + 1);
            Ok(())
        };
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        browser.key(Down, 4, false, &load);
        browser.key(Tab, 4, false, &load);
        for key in [Down, Char('e'), Char('x')] {
            assert!(edit_key(&mut browser, key, &load, &save));
        }
        assert!(browser.typing());
        browser.refresh(files(None), &|path| {
            let mut doc = document(path)?;
            doc.outline.nodes.truncate(1);
            Ok(doc)
        });
        assert!(!browser.typing());
        assert!(
            snapshot(&browser, 56, 18)
                .0
                .iter()
                .any(|line| { line.contains("The selected node is no longer available.") })
        );
        assert!(edit_key(&mut browser, Enter, &load, &save));
        assert_eq!(saves.get(), 0);
        assert!(edit_key(&mut browser, Esc, &load, &save));
        assert!(matches!(browser.screen(), Some(Screen::Outline(page)) if page.tree.selected == 0));
    }

    #[test]
    fn switching_panes_preserves_the_property_cursor_and_draft() {
        use KeyCode::*;
        let load = |_: &str| editing_document("old");
        let save = |_: &EditTarget, _: &str| Err(io::Error::other("unexpected save"));
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        let press = |browser: &mut Browser, key| {
            if !edit_key(browser, key, &load, &save) {
                browser.key(key, 4, false, &load);
            }
        };
        for key in [Down, KeyCode::Tab, Down] {
            press(&mut browser, key);
        }
        for typing in [false, true] {
            if typing {
                press(&mut browser, Char('e'));
                press(&mut browser, Char('x'));
                press(&mut browser, Left);
            }
            press(&mut browser, BackTab);
            for width in [48, 80] {
                let rows = snapshot(&browser, width, 20).0;
                assert_eq!(browser.focus, Focus::Explorer);
                assert!(rows.iter().any(|line| line.contains("┌─Explorer")));
            }
            press(&mut browser, BackTab);
            let cursor = browser.property_cursor().expect("selected property");
            assert_eq!(cursor.row, 1);
            assert_eq!(
                cursor.draft.as_ref().map(|d| (d.text.as_str(), d.caret)),
                typing.then_some(("oldx", 3))
            );
        }
    }

    #[test]
    fn removing_a_file_with_a_draft_explains_its_closure_in_the_explorer() {
        use KeyCode::*;
        let load = |_: &str| editing_document("old");
        let save = |_: &EditTarget, _: &str| Err(io::Error::other("unexpected save"));
        for focus in [Focus::Explorer, Focus::Outline] {
            for error in [None, Some("source unavailable")] {
                let mut browser = Browser::new(files(None));
                browser.enter(&load);
                browser.key(Down, 4, false, &load);
                browser.key(Tab, 4, false, &load);
                for key in [Down, Char('e')] {
                    assert!(edit_key(&mut browser, key, &load, &save));
                }
                browser.focus = focus;
                browser.refresh(files(error), &load);
                let mut removed = files(None);
                removed.files.clear();
                browser.refresh(removed, &load);
                browser.refresh(files(None), &load);
                let rows = snapshot(&browser, 58, 16).0;
                assert!(browser.open_path().is_none());
                assert_eq!(browser.focus, Focus::Explorer);
                assert!(rows.iter().any(|line| line.contains("┌─Explorer")));
                assert!(rows.iter().any(|line| {
                    line.contains("Draft closed because notes.md is no longer tracked.")
                }));
                browser.enter(&load);
                assert!(browser.messages().next().is_none());
            }
        }
    }

    #[test]
    fn losing_a_row_cancels_its_pending_save() {
        use KeyCode::*;
        let load = |_: &str| editing_document("old");
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        browser.key(Down, 4, false, &load);
        browser.key(Tab, 4, false, &load);
        for key in [Down, Char('e')] {
            assert!(browser.edit_key(key, |_, _, _| Err(io::Error::other(
                "unexpected submission"
            ))));
        }
        let (_tx, rx) = std::sync::mpsc::channel();
        let mut lifetime = None;
        assert!(browser.edit_key(Enter, |_, _, active| {
            lifetime = Some(active);
            Ok(rx)
        }));
        let lifetime = lifetime.expect("submitted");
        assert!(!browser.poll_save(&load));
        assert!(browser.edit_key(Enter, |_, _, _| Err(io::Error::other(
            "unexpected submission"
        ))));
        assert!(lifetime.upgrade().is_some());
        browser.refresh(files(None), &document);
        assert!(lifetime.upgrade().is_none());
        assert!(browser.property_cursor().is_some_and(|c| c.error.is_some()));
    }

    #[test]
    fn a_draft_stays_with_its_declaration_when_the_display_name_changes() {
        use KeyCode::*;
        use std::cell::Cell;

        let collision = Cell::new(false);
        let load = |_: &str| {
            let mut doc = editing_document("1")?;
            let mut target = doc.edits.remove(&(1, 2)).expect("fixture target");
            target.plugin = "@tags".into();
            target.field = "review.priority".into();
            target.row_name.clone_from(&target.field);
            let row = |name: &str, value: &str| Property {
                name: name.into(),
                value: value.into(),
                inline: false,
            };
            let mut rows = vec![row("priority", "1")];
            if collision.get() {
                rows = vec![row("issue.priority", "3"), row("review.priority", "1")];
            }
            doc.edits.insert((1, rows.len() - 1), target);
            doc.properties = Arc::new(NodeProperties::from([(1, rows)]));
            Ok(doc)
        };
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        browser.key(Down, 4, false, &load);
        browser.key(Char('p'), 4, false, &load);
        let saved = Cell::new(false);
        let save = |target: &EditTarget, value: &str| {
            assert_eq!(target.field, "review.priority");
            assert_eq!(value, "12");
            saved.set(true);
            Ok(())
        };
        for key in [Char('e'), Char('2')] {
            assert!(edit_key(&mut browser, key, &load, &save));
        }
        collision.set(true);
        browser.refresh(files(None), &load);
        assert_eq!(browser.property_cursor().map(|cursor| cursor.row), Some(1));
        assert!(edit_key(&mut browser, Enter, &load, &save));
        assert!(saved.get());
    }

    #[test]
    fn two_rows_bound_to_the_same_field_keep_their_selection_on_refresh_and_save() {
        use KeyCode::*;
        use std::cell::{Cell, RefCell};

        let swapped = Cell::new(false);
        let value = RefCell::new(String::from("old"));
        let load = |_: &str| {
            let mut doc = editing_document(&value.borrow())?;
            let rows = Arc::make_mut(&mut doc.properties)
                .get_mut(&1)
                .expect("test rows");
            let mut alias = rows[2].clone();
            alias.name = "Due".into();
            rows.push(alias);
            if swapped.get() {
                rows.swap(2, 3);
            }
            let mut target = doc.edits[&(1, 2)].clone();
            target.row_name.clone_from(&rows[3].name);
            doc.edits.insert((1, 3), target);
            doc.edits
                .get_mut(&(1, 2))
                .expect("first binding")
                .row_name
                .clone_from(&rows[2].name);
            Ok(doc)
        };
        let save = |_: &EditTarget, text: &str| {
            text.clone_into(&mut value.borrow_mut());
            Ok(())
        };
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        browser.key(Down, 4, false, &load);
        browser.key(Tab, 4, false, &load);
        for key in [Down, Down, Char('e'), Char('x')] {
            assert!(edit_key(&mut browser, key, &load, &save));
        }
        browser.refresh(files(None), &load);
        assert_eq!(browser.property_cursor().map(|c| c.row), Some(2));
        swapped.set(true);
        browser.refresh(files(None), &load);
        assert_eq!(browser.property_cursor().map(|c| c.row), Some(1));
        swapped.set(false);
        assert!(edit_key(&mut browser, Enter, &load, &save));
        assert_eq!(value.borrow().as_str(), "oldx");
        assert!(
            snapshot(&browser, 48, 18)
                .0
                .iter()
                .any(|line| { line.contains("│>") && line.contains("Due: oldx") })
        );
    }

    fn reading_passage() -> Browser {
        let mut browser = Browser::new(files(None));
        browser.key(KeyCode::Enter, 5, false, &document);
        browser.key(KeyCode::Right, 5, false, &document);
        browser.key(KeyCode::PageDown, 5, true, &document);
        browser
    }

    #[test]
    fn theme_and_config_updates_keep_the_scrolled_page_without_reloading() {
        let mut browser = reading_passage();
        let load = |_: &str| Err(io::Error::other("unexpected document reload"));
        browser.apply(
            BrowserUpdate::Theme(BrowserTheme {
                diagnostic: Some("invalid selector".into()),
                ..BrowserTheme::default()
            }),
            &load,
        );
        assert!(
            matches!(browser.screen(), Some(Screen::Outline(page)) if page.tree.selected == 1 && page.scroll == 5)
        );
        let mut list = files(None);
        list.messages
            .push("Watcher reported an unreadable directory".into());
        browser.apply(BrowserUpdate::Files(list), &document);
        assert_eq!(
            browser.messages().collect::<Vec<_>>(),
            [
                "invalid selector",
                "Watcher reported an unreadable directory"
            ]
        );
    }

    #[test]
    fn backtab_preserves_the_node_and_enter_opens_the_file_root() {
        let mut browser = reading_passage();
        browser.key(KeyCode::BackTab, 5, false, &document);
        assert!(
            matches!(browser.screen(), Some(Screen::Outline(page)) if page.tree.selected == 1 && page.scroll == 5)
        );
        browser.key(KeyCode::Enter, 5, false, &document);
        assert!(
            matches!(browser.screen(), Some(Screen::Outline(page)) if page.tree.selected == 0 && page.scroll == 0)
        );
    }

    #[test]
    fn opening_properties_keeps_the_expanded_branch_and_first_child_in_view() {
        use KeyCode::{Down, Enter, Right, Tab};
        let load = |path: &str| {
            let mut doc = document(path)?;
            let branch = doc.outline.nodes[1].clone();
            for label in ["one", "two", "three"] {
                let mut sibling = branch.clone();
                sibling.path = format!("{path}#{label}");
                sibling.label = label.into();
                doc.outline.nodes.insert(1, sibling);
            }
            let mut child = branch;
            child.path.push_str("/child");
            child.label = "child".into();
            doc.outline.nodes.push(child);
            doc.properties = Arc::new(NodeProperties::from([(
                4,
                vec![Property {
                    name: "flag".into(),
                    value: "on".into(),
                    inline: true,
                }],
            )]));
            Ok(doc)
        };
        let mut browser = Browser::new(files(None));
        for key in [Enter, Down, Down, Down, Down, Right] {
            browser.key(key, 3, false, &load);
        }
        assert!(
            snapshot(&browser, 100, 16)
                .0
                .iter()
                .any(|r| r.trim_end_matches('│').trim_end().ends_with("child"))
        );
        browser.key(Tab, 3, false, &load);
        let rows = snapshot(&browser, 100, 16).0;
        assert!(
            rows.windows(3).any(|r| r[1].contains('>')
                && r[0].trim_end_matches('│').trim_end().ends_with("passage")
                && r[1]
                    .trim_end_matches('│')
                    .trim_end()
                    .ends_with("├─⚬ flag: on")
                && r[2].trim_end_matches('│').trim_end().ends_with("└─  child")),
            "{rows:?}"
        );
        for key in [KeyCode::Esc, KeyCode::Left] {
            browser.key(key, 3, false, &load);
        }
        let folded = snapshot(&browser, 100, 16).0.join("\n");
        assert!(
            folded.contains("└─⚬ flag: on") && !folded.contains("└─  child"),
            "{folded}"
        );
        browser.key(Right, 3, false, &load);
        assert!(
            snapshot(&browser, 100, 16)
                .0
                .join("\n")
                .contains("├─⚬ flag: on")
        );
    }

    #[test]
    fn inline_rows_stay_with_their_node_through_navigation_and_refresh() {
        use KeyCode::{BackTab, Down, Enter, PageDown, Right, Tab};

        let load = |path: &str| {
            let mut doc = document(path)?;
            let mut child = doc.outline.nodes[1].clone();
            child.path.push_str("/inner");
            child.label = "inner".into();
            doc.outline.nodes.push(child);
            let prop = |name: &str, value: &str, inline| Property {
                name: name.into(),
                value: value.into(),
                inline,
            };
            doc.properties = Arc::new(NodeProperties::from([
                (
                    1,
                    vec![prop("flag", "outer", true), prop("range", "hidden", false)],
                ),
                (2, vec![prop("n\x1b", "a\nb", true)]),
            ]));
            Ok(doc)
        };
        for width in [45, 90] {
            let mut browser = Browser::new(files(None));
            browser.key(Enter, 3, false, &load);
            let root = snapshot(&browser, width, 25).0;
            browser.key(Tab, 3, false, &load);
            assert_eq!(snapshot(&browser, width, 25).0, root);
            browser.key(Down, 3, false, &load);
            browser.key(PageDown, 3, true, &load);
            browser.key(Tab, 3, false, &load);
            browser.key(KeyCode::Esc, 3, false, &load);
            let collapsed = snapshot(&browser, width, 25).0;
            assert!(collapsed.iter().any(|r| r.contains("⚬ flag: outer")));
            assert!(
                collapsed
                    .iter()
                    .any(|r| r.trim_end_matches('│').trim_end().ends_with("line 3"))
            );
            assert!(
                !collapsed
                    .iter()
                    .any(|r| r.contains("inner") || r.contains("hidden"))
            );
            browser.key(Right, 3, false, &load);
            browser.key(Down, 3, false, &load);
            let short = snapshot(&browser, width, 10).0;
            assert!(
                short
                    .iter()
                    .any(|r| r.contains('>')
                        && r.trim_end_matches('│').trim_end().ends_with("inner")),
                "{short:?}"
            );
            browser.key(Tab, 3, false, &load);
            browser.key(KeyCode::Esc, 3, false, &load);
            let rows = snapshot(&browser, width, 25).0;
            assert!(
                rows.windows(4).any(
                    |r| r[0].trim_end_matches('│').trim_end().ends_with("passage")
                        && r[1]
                            .trim_end_matches('│')
                            .trim_end()
                            .ends_with("⚬ flag: outer")
                        && r[2].contains('>')
                        && r[2].trim_end_matches('│').trim_end().ends_with("inner")
                        && r[3].trim_end_matches('│').trim_end().ends_with("⚬ n�: a�b")
                ),
                "{rows:?}"
            );
            browser.key(PageDown, 3, true, &load);
            let scrolled = snapshot(&browser, width, 25).0;
            browser.key(BackTab, 3, false, &load);
            assert!(browser.focus == Focus::Explorer);
            browser.key(BackTab, 3, false, &load);
            assert_eq!(snapshot(&browser, width, 25).0, scrolled);

            browser.refresh(files(None), &|path| {
                let mut refreshed = load(path)?;
                let mut added = refreshed.outline.nodes[1].clone();
                added.path = "notes.md#new".into();
                added.label = "new".into();
                refreshed.outline.nodes.insert(1, added);
                refreshed.properties = Arc::new(
                    refreshed
                        .properties
                        .iter()
                        .map(|(index, props)| (index + 1, props.clone()))
                        .collect(),
                );
                Ok(refreshed)
            });
            let rows = snapshot(&browser, width, 25).0;
            assert!(
                rows.iter()
                    .any(|r| r.contains('>')
                        && r.trim_end_matches('│').trim_end().ends_with("inner"))
            );
            assert!(rows.iter().any(|r| {
                r.trim_end_matches('│')
                    .trim_end()
                    .ends_with("⚬ flag: outer")
            }));
            assert!(
                rows.iter()
                    .any(|r| r.trim_end_matches('│').trim_end().ends_with("⚬ n�: a�b"))
            );
            assert!(
                rows.iter()
                    .any(|r| r.trim_end_matches('│').trim_end().ends_with("line 3"))
            );
            browser.key(Tab, 3, false, &load);
            let rows = snapshot(&browser, width, 25).0;
            assert!(rows.iter().any(|r| {
                r.trim_end_matches('│')
                    .trim_end()
                    .ends_with("⚬ flag: outer")
            }));
            assert!(!rows.iter().any(|r| r.contains("⚬ n�")));
        }
    }

    #[test]
    fn file_picker_pages_through_wrapped_diagnostics() {
        let mut browser = reading_passage();
        browser.key(KeyCode::Esc, 0, false, &document);
        browser.list.messages = vec![
            "a".repeat(61),
            "second warning".into(),
            "last warning".into(),
        ];
        let (first_rows, first) = snapshot(&browser, 30, 7);
        assert!(first_rows.iter().any(|row| row.contains("│> notes.md")));
        assert!(first_rows.iter().take(5).all(|row| !row.contains("aaa")));
        assert!(first_rows[5].contains(&"a".repeat(30)));
        assert!(first.more);
        browser.key(KeyCode::PageDown, first.page_height, first.more, &document);
        let (last_rows, last) = snapshot(&browser, 30, 7);
        assert!(last.more);
        assert!(
            last_rows
                .last()
                .is_some_and(|row| row.contains("second warning"))
        );
        browser.key(KeyCode::PageDown, last.page_height, last.more, &document);
        let (end_rows, end) = snapshot(&browser, 30, 7);
        assert!(!end.more);
        assert!(
            end_rows
                .iter()
                .skip(5)
                .any(|row| row.contains("last warning"))
        );
        browser.key(KeyCode::PageUp, end.page_height, end.more, &document);
        browser.key(KeyCode::PageUp, last.page_height, last.more, &document);
        assert_eq!(snapshot(&browser, 30, 7).0, first_rows);

        browser.key(KeyCode::PageDown, first.page_height, first.more, &document);
        let mut changed = files(None);
        changed.messages.push("new warning".into());
        browser.refresh(changed, &document);
        assert!(
            snapshot(&browser, 30, 7)
                .0
                .iter()
                .any(|row| row.contains("new warning"))
        );
    }

    #[test]
    fn move_rejections_appear_only_in_the_message_bar() {
        let mut browser = reading_passage();
        let rejection = "The selected subtree cannot move to this sibling position.";
        browser.closed_draft_message = Some(rejection.into());
        let (rows, _) = snapshot(&browser, 100, 14);
        assert!(rows.last().is_some_and(|row| row.contains(rejection)));
        assert!(
            rows[..rows.len() - 1]
                .iter()
                .all(|row| !row.contains("subtree"))
        );
    }

    #[test]
    fn file_error_pages_survive_refresh_until_the_message_changes() {
        let mut browser = reading_passage();
        let message = format!("{}\nline 9, column 7", "x".repeat(44));
        browser.refresh(files(Some(&message)), &document);
        let (first_rows, first) = snapshot(&browser, 22, 5);
        assert!(first_rows.iter().any(|row| row.contains(&"x".repeat(20))));
        assert!(first.more);

        let mut pages = 0;
        let mut paging = first;
        while paging.more && pages < message.len() {
            assert!(paging.page_height > 0);
            browser.key(
                KeyCode::PageDown,
                paging.page_height,
                paging.more,
                &document,
            );
            paging = snapshot(&browser, 22, 5).1;
            pages += 1;
        }
        let (last_rows, last) = snapshot(&browser, 22, 5);
        assert!(last_rows.iter().any(|row| row.contains("line 9, column 7")));
        assert!(!last.more);
        browser.refresh(files(Some(&message)), &document);
        assert_eq!(snapshot(&browser, 22, 5).0, last_rows);
        for _ in 0..pages {
            browser.key(KeyCode::PageUp, last.page_height, false, &document);
        }
        assert_eq!(snapshot(&browser, 22, 5).0, first_rows);

        browser.key(KeyCode::PageDown, last.page_height, true, &document);
        browser.refresh(files(Some("new error")), &document);
        assert!(
            snapshot(&browser, 22, 5)
                .0
                .iter()
                .any(|row| row.contains("new error"))
        );
    }

    #[test]
    fn narrow_outline_keeps_an_idle_bar_below_the_source_border() {
        let browser = reading_passage();
        let rows = snapshot(&browser, 24, 12).0;
        assert_eq!(rows[rows.len() - 2], format!("└{}┘", "─".repeat(22)));
        assert_eq!(rows.last().expect("message bar"), "");
        assert!(rows.iter().any(|row| row.contains("passage")));
        assert!(
            rows.iter()
                .any(|row| row.trim_end_matches('│').trim_end().ends_with("line 5"))
        );
        assert_eq!(snapshot(&browser, 1, 1).0, [">"]);
    }

    #[test]
    fn unrelated_refresh_preserves_the_visible_passage() {
        let mut browser = reading_passage();
        let before = snapshot(&browser, 80, 12).0;
        assert!(
            before
                .iter()
                .any(|row| row.trim_end_matches('│').trim_end().ends_with("line 5"))
        );
        browser.refresh(files(None), &document);
        assert_eq!(snapshot(&browser, 80, 12).0, before);
    }

    #[test]
    fn changing_the_selected_passage_resets_its_scroll() {
        let mut browser = reading_passage();
        browser.refresh(files(None), &|path| {
            let mut changed = document(path)?;
            changed.bytes[0] = b'L';
            Ok(changed)
        });
        let rows = snapshot(&browser, 80, 12).0;
        assert!(
            rows.iter()
                .any(|row| row.trim_end_matches('│').trim_end().ends_with("Line 0"))
        );
        assert!(
            rows.iter()
                .any(|row| row.contains('>') && row.contains("passage"))
        );
    }

    #[test]
    fn repair_restores_selection_without_exposing_stale_text() {
        let mut browser = reading_passage();
        let before = snapshot(&browser, 80, 12).0;
        for _ in 0..2 {
            browser.refresh(files(Some("syntax error")), &document);
            let error = snapshot(&browser, 80, 12).0;
            assert!(error.iter().any(|row| {
                row.trim_end_matches('│')
                    .trim_end()
                    .ends_with("syntax error")
            }));
            assert!(!error.iter().any(|row| row.contains("line 5")));
        }
        browser.refresh(files(None), &document);
        assert_eq!(snapshot(&browser, 80, 12).0, before);
    }
}
