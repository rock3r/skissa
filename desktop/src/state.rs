use crate::engine::{
    Effort, ImageFormat, MetadataFlags, OptimizeConfig, OptimizeMode, OutputFormat, inspect_header,
    optimize_bytes, output_filename,
};
use crate::outcome::{ItemOutcome, batch_status_summary};
use crate::save_plan::{
    SaveCandidate, SourceStamp, capture_source_stamp, execute_folder_export, plan_folder_export,
    sanitize_filename, stamp_matches, write_new_file_atomic, write_replace_atomic,
};
use rune::{ImageCache, LiveRegion, Tx, Waker};
use ruwel::dialog;
use ruwel::image::{
    BytesFetcherFactory, ComponentRegistry, ImageData, ImageLoader, ImagePresentation,
    ImageRequest, ImageSlot, RuneDecoderFactory, Scale, Size, SizeSpec, WakerRegistration,
};
use ruwel::list_selection::{ListSelection, SelectionMode};
use ruwel::menu::MenuState;
use ruwel::popup;
use ruwel::scrollable_container::{HasScrolls, Scrolls};
use ruwel::selectable_list::{ListItem, SelectableList};
use ruwel::tooltip::TooltipState;
use ruwel::{HasIx, Icons, Ix, icons::{Bundle, Embedded}};
use ruwel_app::tasks::TaskList;
use ruwel_app_core::tasks::Outcome;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const DROP_BOX_SVG_LIGHT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96" viewBox="0 0 96 96" fill="none">
  <rect x="6" y="6" width="84" height="84" rx="18" stroke="#B6BAC4" stroke-width="3.5" stroke-dasharray="10 8"/>
</svg>"##;

const DROP_BOX_SVG_DARK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96" viewBox="0 0 96 96" fill="none">
  <rect x="6" y="6" width="84" height="84" rx="18" stroke="#5A5F6B" stroke-width="3.5" stroke-dasharray="10 8"/>
</svg>"##;

/// Mathematically centered downward arrow (x=48, y=31..65 -> exact midpoint 48.0).
const DROP_ARROW_SVG_LIGHT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96" viewBox="0 0 96 96" fill="none">
  <path d="M48 31v32m0 0l-13-13m13 13l13-13" stroke="#9EA3B0" stroke-width="5" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"##;

const DROP_ARROW_SVG_DARK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96" viewBox="0 0 96 96" fill="none">
  <path d="M48 31v32m0 0l-13-13m13 13l13-13" stroke="#767C8A" stroke-width="5" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"##;

const STATUS_OK_LIGHT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none">
  <circle cx="8" cy="8" r="6.5" fill="#1F8855"/>
  <path d="M5.2 8.2L7.1 10.1L10.9 6.1" stroke="#FFFFFF" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"##;
const STATUS_OK_DARK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none">
  <circle cx="8" cy="8" r="6.5" fill="#32A86C"/>
  <path d="M5.2 8.2L7.1 10.1L10.9 6.1" stroke="#18231C" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"##;

const STATUS_UNCHANGED_LIGHT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none">
  <circle cx="8" cy="8" r="6" stroke="#8C929E" stroke-width="1.5"/>
  <path d="M5.5 8.2L7.2 9.9L10.6 6.3" stroke="#8C929E" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"##;
const STATUS_UNCHANGED_DARK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none">
  <circle cx="8" cy="8" r="6" stroke="#828894" stroke-width="1.5"/>
  <path d="M5.5 8.2L7.2 9.9L10.6 6.3" stroke="#828894" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"##;

const STATUS_WARN_LIGHT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none">
  <circle cx="8" cy="8" r="6.5" fill="#D9820B"/>
  <path d="M8 4.8V8.6" stroke="#FFFFFF" stroke-width="1.7" stroke-linecap="round"/>
  <circle cx="8" cy="11.1" r="0.95" fill="#FFFFFF"/>
</svg>"##;
const STATUS_WARN_DARK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none">
  <circle cx="8" cy="8" r="6.5" fill="#E8A23A"/>
  <path d="M8 4.8V8.6" stroke="#241B0D" stroke-width="1.8" stroke-linecap="round"/>
  <circle cx="8" cy="11.1" r="1.0" fill="#241B0D"/>
</svg>"##;

const STATUS_ERROR_LIGHT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none">
  <circle cx="8" cy="8" r="6.5" fill="#D13438"/>
  <path d="M5.7 5.7L10.3 10.3M10.3 5.7L5.7 10.3" stroke="#FFFFFF" stroke-width="1.7" stroke-linecap="round"/>
</svg>"##;
const STATUS_ERROR_DARK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none">
  <circle cx="8" cy="8" r="6.5" fill="#E55C60"/>
  <path d="M5.7 5.7L10.3 10.3M10.3 5.7L5.7 10.3" stroke="#261314" stroke-width="1.8" stroke-linecap="round"/>
</svg>"##;

const STATUS_QUEUED_LIGHT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none">
  <circle cx="8" cy="8" r="6" stroke="#8C929E" stroke-width="1.5"/>
  <path d="M8 5.2V8.2L10.1 9.5" stroke="#8C929E" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"##;
const STATUS_QUEUED_DARK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none">
  <circle cx="8" cy="8" r="6" stroke="#828894" stroke-width="1.5"/>
  <path d="M8 5.2V8.2L10.1 9.5" stroke="#828894" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"##;

static SKISSA_APP_ICONS: &[(&str, &[u8])] = &[
    ("skissa/drop_box.svg", DROP_BOX_SVG_LIGHT),
    ("skissa/drop_box_dark.svg", DROP_BOX_SVG_DARK),
    ("skissa/drop_arrow.svg", DROP_ARROW_SVG_LIGHT),
    ("skissa/drop_arrow_dark.svg", DROP_ARROW_SVG_DARK),
    ("skissa/status_ok.svg", STATUS_OK_LIGHT),
    ("skissa/status_ok_dark.svg", STATUS_OK_DARK),
    ("skissa/status_unchanged.svg", STATUS_UNCHANGED_LIGHT),
    ("skissa/status_unchanged_dark.svg", STATUS_UNCHANGED_DARK),
    ("skissa/status_warn.svg", STATUS_WARN_LIGHT),
    ("skissa/status_warn_dark.svg", STATUS_WARN_DARK),
    ("skissa/status_error.svg", STATUS_ERROR_LIGHT),
    ("skissa/status_error_dark.svg", STATUS_ERROR_DARK),
    ("skissa/status_queued.svg", STATUS_QUEUED_LIGHT),
    ("skissa/status_queued_dark.svg", STATUS_QUEUED_DARK),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeChoice {
    System,
    Light,
    Dark,
}

#[allow(dead_code)]
impl ThemeChoice {
    pub fn next(self) -> Self {
        match self {
            Self::System => Self::Light,
            Self::Light => Self::Dark,
            Self::Dark => Self::System,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "Theme: Auto",
            Self::Light => "Theme: Light",
            Self::Dark => "Theme: Dark",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewMode {
    SideBySide = 0,
    Optimized = 1,
    Original = 2,
}

impl PreviewMode {
    pub fn from_index(i: usize) -> Self {
        match i {
            1 => Self::Optimized,
            2 => Self::Original,
            _ => Self::SideBySide,
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backdrop {
    Surface = 0,
    Light = 1,
    Dark = 2,
}

impl Backdrop {
    pub fn from_index(i: usize) -> Self {
        match i {
            1 => Self::Light,
            2 => Self::Dark,
            _ => Self::Surface,
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }
}

#[derive(Clone, Debug)]
pub enum ItemStatus {
    Queued,
    Running,
    Done {
        out_bytes: Arc<[u8]>,
        out_format: ImageFormat,
        out_name: String,
        elapsed_ms: u64,
    },
    Error(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    Quality,
    Optimization,
}

impl SettingsTab {
    pub fn index(self) -> usize {
        match self {
            Self::General => 0,
            Self::Quality => 1,
            Self::Optimization => 2,
        }
    }
    pub fn from_index(i: usize) -> Self {
        match i {
            1 => Self::Quality,
            2 => Self::Optimization,
            _ => Self::General,
        }
    }
}

#[derive(Default)]
pub struct BottomBarTooltips {
    pub add: TooltipState,
    pub export: TooltipState,
    pub clear: TooltipState,
    pub inspector: TooltipState,
    pub settings: TooltipState,
}

impl BottomBarTooltips {
    pub fn poll(&mut self, style: &ruwel::theme::TooltipStyle, clock: f64, presses: u32, tx: &mut Tx) -> bool {
        let mut changed = false;
        for tip in [
            &mut self.add,
            &mut self.export,
            &mut self.clear,
            &mut self.inspector,
            &mut self.settings,
        ] {
            let (c, next) = tip.poll(style, clock, presses);
            changed |= c;
            if let Some(at) = next {
                tx.wake_at(at);
            }
        }
        changed
    }
}

pub struct RowContextMenu {
    pub item_id: u64,
    pub at: (f32, f32),
}

#[derive(Clone, Debug)]
pub struct QueueItem {
    pub id: u64,
    pub name: String,
    pub source_path: Option<PathBuf>,
    pub source_stamp: Option<SourceStamp>,
    pub backup_path: Option<PathBuf>,
    pub orig_bytes: Arc<[u8]>,
    pub orig_format: ImageFormat,
    pub width: u32,
    pub height: u32,
    /// Per-item transcode override (set when right-click transcoding from original).
    pub target_fmt: Option<OutputFormat>,
    pub status: ItemStatus,
    pub generation: u64,
    pub saved_to: Option<PathBuf>,
}

impl QueueItem {
    pub fn key(&self) -> String {
        format!("item_{}", self.id)
    }

    pub fn outcome(&self) -> ItemOutcome {
        match &self.status {
            ItemStatus::Queued => ItemOutcome::queued(self.orig_bytes.len(), self.orig_format),
            ItemStatus::Running => ItemOutcome::running(self.orig_bytes.len(), self.orig_format),
            ItemStatus::Error(err) => {
                ItemOutcome::failed(self.orig_bytes.len(), self.orig_format, err.clone())
            }
            ItemStatus::Done {
                out_bytes,
                out_format,
                elapsed_ms,
                ..
            } => ItemOutcome::from_done(
                self.orig_bytes.len(),
                out_bytes.len(),
                self.orig_format,
                *out_format,
                *elapsed_ms,
            ),
        }
    }

    pub fn list_label(&self) -> String {
        self.outcome().queue_row_label(&self.name)
    }
}

pub struct BatchJobResult {
    pub generation: u64,
    pub results: Vec<(u64, Result<crate::engine::OptimizeOutput, String>)>,
}

pub struct SkissaApp {
    pub ix: Ix,
    pub icons: Icons,
    pub config: OptimizeConfig,
    /// Whether files dropped/added from disk are automatically replaced in-place (default: true).
    pub save_in_place: bool,
    /// Whether untouched originals are backed up to `/tmp/skissa-backups/...` before in-place writes (default: true, opt-out).
    pub backup_originals_to_tmp: bool,
    pub backup_dir: PathBuf,
    pub show_inspector: bool,
    pub settings_open: bool,
    pub settings_tab: SettingsTab,
    pub theme_choice: ThemeChoice,
    pub preview_mode: PreviewMode,
    pub backdrop: Backdrop,
    pub split_fraction: f32,
    pub drop_hovered: bool,
    pub items: Vec<QueueItem>,
    pub list: SelectableList,
    pub scrolls: Scrolls,
    pub tips: BottomBarTooltips,
    pub row_ctx: Option<RowContextMenu>,
    pub row_ctx_menu: MenuState,
    pub background: TaskList<SkissaApp>,
    pub status_line: String,
    pub next_id: u64,
    pub run_gen: u64,
    pub image_loader: ImageLoader,
    pub orig_preview: ImagePresentation,
    pub opt_preview: ImagePresentation,
    pub registration: WakerRegistration,
}

impl HasIx for SkissaApp {
    fn ix(&self) -> &Ix {
        &self.ix
    }
    fn ix_mut(&mut self) -> &mut Ix {
        &mut self.ix
    }
}

impl HasScrolls for SkissaApp {
    fn scrolls(&self) -> &Scrolls {
        &self.scrolls
    }
}

impl SkissaApp {
    pub fn new() -> Self {
        let icons = Icons::with_sources(
            Arc::new(|| {}),
            vec![Box::new(Bundle::new(SKISSA_APP_ICONS)), Box::new(Embedded)],
        )
        .blocking();
        let cache = Arc::new(ImageCache::new(Arc::new(|| {})));
        let image_loader = ImageLoader::builder()
            .components(
                ComponentRegistry::new()
                    .add_fetcher_factory(BytesFetcherFactory)
                    .add_decoder_factory(RuneDecoderFactory::new(cache)),
            )
            .memory_cache_bytes(64 << 20)
            .build();
        let registration = image_loader.register_waker(Arc::new(|| {}));
        let orig_preview = ImageSlot::new().presentation(&registration);
        let opt_preview = ImageSlot::new().presentation(&registration);

        let backup_dir = std::env::temp_dir()
            .join("skissa-backups")
            .join(format!("session-{}", std::process::id()));

        Self {
            ix: Ix::tracking_activation(),
            icons,
            config: OptimizeConfig::default(),
            save_in_place: true,
            backup_originals_to_tmp: true,
            backup_dir,
            show_inspector: false,
            settings_open: false,
            settings_tab: SettingsTab::General,
            theme_choice: ThemeChoice::System,
            preview_mode: PreviewMode::SideBySide,
            backdrop: Backdrop::Surface,
            split_fraction: 0.36,
            drop_hovered: false,
            items: Vec::new(),
            list: SelectableList::new(Vec::new(), SelectionMode::Single),
            scrolls: Scrolls::default(),
            tips: BottomBarTooltips::default(),
            row_ctx: None,
            row_ctx_menu: MenuState::default(),
            background: TaskList::default(),
            status_line: "Drop images above, or click + to add files".to_owned(),
            next_id: 1,
            run_gen: 1,
            image_loader,
            orig_preview,
            opt_preview,
            registration,
        }
    }

    pub fn toggle_inspector(&mut self) {
        self.show_inspector = !self.show_inspector;
    }

    pub fn open_settings(&mut self) {
        self.close_row_context_menu_silent();
        if !self.settings_open {
            self.settings_open = true;
            dialog::opened(self, "settings_dialog");
        }
    }

    pub fn close_settings(&mut self, tx: &mut Tx) {
        if self.settings_open {
            self.settings_open = false;
            dialog::closed(self, tx);
        }
    }

    pub fn open_row_context_menu(&mut self, item_id: u64, at: (f32, f32)) {
        if let Some(idx) = self.items.iter().position(|it| it.id == item_id) {
            self.select_index(idx);
        }
        self.row_ctx = Some(RowContextMenu { item_id, at });
        self.row_ctx_menu = MenuState::default();
        popup::opened(self, "row_context_menu");
    }

    pub fn close_row_context_menu(&mut self, tx: &mut Tx) {
        if self.row_ctx.take().is_some() {
            popup::closed(self, tx);
        }
    }

    fn close_row_context_menu_silent(&mut self) {
        self.row_ctx = None;
    }

    pub fn register_waker(&mut self, waker: Waker) {
        self.registration = self.image_loader.register_waker(waker);
        self.orig_preview = ImageSlot::new().presentation(&self.registration);
        self.opt_preview = ImageSlot::new().presentation(&self.registration);
    }

    pub fn selected_index(&self) -> Option<usize> {
        let keys = self.list.selected_keys();
        if let Some(sel_key) = keys.first()
            && let Some(idx) = self.items.iter().position(|it| it.key() == *sel_key)
        {
            return Some(idx);
        }
        if self.items.is_empty() { None } else { Some(0) }
    }

    pub fn select_index(&mut self, idx: usize) {
        if let Some(item) = self.items.get(idx) {
            let k = item.key();
            self.list.selection = ListSelection::of(&[k.as_str()], Some(idx));
        }
    }

    pub fn move_selection(&mut self, delta: isize) {
        if self.items.is_empty() {
            return;
        }
        let cur = self.selected_index().unwrap_or(0) as isize;
        let max_idx = (self.items.len() - 1) as isize;
        let next = (cur + delta).clamp(0, max_idx) as usize;
        self.select_index(next);
    }

    pub fn selected_item(&self) -> Option<&QueueItem> {
        let keys = self.list.selected_keys();
        if let Some(sel_key) = keys.first()
            && let Some(item) = self.items.iter().find(|it| it.key() == *sel_key)
        {
            return Some(item);
        }
        self.items.first()
    }

    pub fn sync_list_items(&mut self) {
        let prev_sel = self.list.selected_keys().first().map(|s| (*s).to_owned());
        self.list.items = self
            .items
            .iter()
            .map(|it| ListItem {
                key: it.key(),
                label: it.list_label(),
                selectable: true,
            })
            .collect();
        if self.items.is_empty() {
            self.list.selection = ListSelection::default();
        } else if prev_sel.is_none()
            || !self
                .items
                .iter()
                .any(|it| Some(it.key()) == prev_sel)
        {
            let first = self.items[0].key();
            self.list.selection = ListSelection::of(&[first.as_str()], Some(0));
        }
    }

    pub fn add_paths(&mut self, paths: &[PathBuf]) {
        let mut expanded = Vec::new();
        for p in paths {
            collect_supported_files(p, &mut expanded);
        }
        if expanded.is_empty() {
            self.status_line =
                "No PNG, APNG, GIF, JPEG, WebP, SVG, or AVD files found in dropped selection."
                    .to_owned();
            return;
        }
        let mut new_ids = Vec::new();
        for path in expanded {
            match std::fs::read(&path) {
                Ok(bytes) => {
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "image.png".to_owned());
                    if let Some(id) = self.push_raw_item(name, Some(path), bytes) {
                        new_ids.push(id);
                    }
                }
                Err(err) => {
                    self.status_line = format!("Could not read {}: {err}", path.display());
                }
            }
        }
        if !new_ids.is_empty() {
            self.sync_list_items();
            self.start_compression_for(new_ids);
        }
    }

    fn push_raw_item(
        &mut self,
        name: String,
        source_path: Option<PathBuf>,
        bytes: Vec<u8>,
    ) -> Option<u64> {
        let (fmt, w, h) = inspect_header(&bytes);
        if fmt == ImageFormat::Unknown {
            self.status_line =
                format!("Skipped {name}: not a PNG, APNG, GIF, JPEG, WebP, SVG, or AVD.");
            return None;
        }
        let id = self.next_id;
        self.next_id += 1;
        let source_stamp = source_path.as_deref().and_then(capture_source_stamp);
        self.items.push(QueueItem {
            id,
            name,
            source_path,
            source_stamp,
            backup_path: None,
            orig_bytes: Arc::from(bytes),
            orig_format: fmt,
            width: w,
            height: h,
            target_fmt: None,
            status: ItemStatus::Queued,
            generation: self.run_gen,
            saved_to: None,
        });
        Some(id)
    }

    /// Transcodes an existing queue item directly from its untouched original bytes (`orig_bytes`),
    /// never double-compressing from an already-optimized output. Inserts the new transcoded row
    /// right below the source item.
    pub fn transcode_from_original(&mut self, source_id: u64, target_fmt: OutputFormat) {
        let Some(pos) = self.items.iter().position(|it| it.id == source_id) else {
            return;
        };
        let src = &self.items[pos];
        let id = self.next_id;
        self.next_id += 1;
        let new_item = QueueItem {
            id,
            name: src.name.clone(),
            source_path: src.source_path.clone(),
            source_stamp: None,
            backup_path: None,
            orig_bytes: src.orig_bytes.clone(),
            orig_format: src.orig_format,
            width: src.width,
            height: src.height,
            target_fmt: Some(target_fmt),
            status: ItemStatus::Queued,
            generation: self.run_gen,
            saved_to: None,
        };
        let insert_at = pos + 1;
        self.items.insert(insert_at, new_item);
        self.sync_list_items();
        self.select_index(insert_at);
        self.start_compression_for(vec![id]);
    }

    /// Restores the untouched original bytes back to `source_path` atomically (one-click undo).
    pub fn restore_original(&mut self, item_id: u64) {
        let Some(item) = self.items.iter_mut().find(|it| it.id == item_id) else {
            return;
        };
        let Some(src_path) = item.source_path.clone() else {
            self.status_line = "No source file path on disk to restore.".to_owned();
            return;
        };
        let original_bytes: Vec<u8> = if let Some(backup) = &item.backup_path
            && let Ok(disk_backup) = std::fs::read(backup)
        {
            disk_backup
        } else {
            item.orig_bytes.to_vec()
        };
        match write_replace_atomic(&src_path, &original_bytes) {
            Ok(()) => {
                item.source_stamp = capture_source_stamp(&src_path);
                item.saved_to = None;
                self.status_line = format!("Restored original {}", item.name);
            }
            Err(err) => {
                self.status_line = format!("Restore failed for {}: {err}", item.name);
            }
        }
    }

    /// Persists one completed item to disk when `save_in_place` is enabled:
    /// - Same-format items: optionally backs up untouched `orig_bytes` to `/tmp/skissa-backups/...`,
    ///   verifies `SourceStamp`, and atomically replaces `source_path`.
    /// - Transcoded items (`target_fmt.is_some()`): writes a non-clobbering sibling file beside
    ///   `source_path` with the new extension.
    pub fn persist_item_if_enabled(&mut self, item_id: u64) -> Option<String> {
        if !self.save_in_place {
            return None;
        }
        let backup_enabled = self.backup_originals_to_tmp;
        let backup_dir = self.backup_dir.clone();
        let meta_modified = self.config.meta != MetadataFlags::KEEP_ALL;

        let item = self.items.iter_mut().find(|it| it.id == item_id)?;
        let src_path = item.source_path.clone()?;
        let ItemStatus::Done {
            out_bytes,
            out_format,
            ..
        } = &item.status
        else {
            return None;
        };
        let out_bytes = out_bytes.clone();
        let out_format = *out_format;

        if item.target_fmt.is_some() && out_format != item.orig_format {
            let parent = src_path.parent()?;
            let desired_name = sanitize_filename(&output_filename(&item.name, out_format));
            let dest = unique_sibling_path(parent, &desired_name);
            match write_new_file_atomic(&dest, out_bytes.as_ref()) {
                Ok(()) => {
                    item.saved_to = Some(dest);
                    None
                }
                Err(err) => Some(format!("Could not write transcoded file: {err}")),
            }
        } else {
            let smaller = out_bytes.len() < item.orig_bytes.len();
            if !smaller && !meta_modified {
                return None;
            }
            if let Some(ref expected_stamp) = item.source_stamp
                && !stamp_matches(&src_path, expected_stamp)
            {
                return Some(format!(
                    "Skipped in-place save for {}: file changed on disk.",
                    item.name
                ));
            }
            if backup_enabled && item.backup_path.is_none() {
                if let Err(err) = std::fs::create_dir_all(&backup_dir) {
                    return Some(format!("Backup dir failed: {err}"));
                }
                let safe = sanitize_filename(&item.name);
                let backup_name = format!("{}_{}", item.id, safe);
                let backup_dest = unique_sibling_path(&backup_dir, &backup_name);
                if let Err(err) = write_new_file_atomic(&backup_dest, item.orig_bytes.as_ref()) {
                    return Some(format!("Backup failed for {}: {err}", item.name));
                }
                item.backup_path = Some(backup_dest);
            }
            match write_replace_atomic(&src_path, out_bytes.as_ref()) {
                Ok(()) => {
                    item.source_stamp = capture_source_stamp(&src_path);
                    item.saved_to = Some(src_path);
                    None
                }
                Err(err) => Some(format!("In-place save failed for {}: {err}", item.name)),
            }
        }
    }

    pub fn remove_item(&mut self, item_id: u64) {
        self.items.retain(|it| it.id != item_id);
        self.sync_list_items();
        if self.items.is_empty() {
            self.status_line = "Drop images above, or click + to add files".to_owned();
        } else {
            self.status_line = format!("{} file(s) in queue.", self.items.len());
        }
    }

    pub fn rerun_all(&mut self) {
        if self.items.is_empty() {
            return;
        }
        self.run_gen += 1;
        let ids: Vec<u64> = self.items.iter().map(|it| it.id).collect();
        for it in &mut self.items {
            it.generation = self.run_gen;
            it.status = ItemStatus::Queued;
            it.saved_to = None;
        }
        self.sync_list_items();
        self.start_compression_for(ids);
    }

    pub fn set_mode(&mut self, mode: OptimizeMode) {
        if self.config.mode != mode {
            self.config.mode = mode;
            self.rerun_all();
        }
    }

    pub fn set_effort(&mut self, effort: Effort) {
        if self.config.effort != effort {
            self.config.effort = effort;
            self.rerun_all();
        }
    }

    pub fn toggle_meta_color(&mut self) {
        self.config.meta.color = !self.config.meta.color;
        self.rerun_all();
    }
    pub fn toggle_meta_camera(&mut self) {
        self.config.meta.camera = !self.config.meta.camera;
        self.rerun_all();
    }
    pub fn toggle_meta_gps(&mut self) {
        self.config.meta.gps = !self.config.meta.gps;
        self.rerun_all();
    }
    pub fn toggle_meta_other(&mut self) {
        self.config.meta.other = !self.config.meta.other;
        self.rerun_all();
    }

    pub fn clear_all(&mut self) {
        self.items.clear();
        self.sync_list_items();
        self.status_line = "Drop images above, or click + to add files".to_owned();
    }

    #[cfg(test)]
    pub fn compress_all_blocking(&mut self) {
        let base_cfg = self.config;
        let ids: Vec<u64> = self.items.iter().map(|it| it.id).collect();
        for it in &mut self.items {
            let mut cfg = base_cfg;
            if let Some(t) = it.target_fmt {
                cfg.out_fmt = t;
            }
            match optimize_bytes(&it.orig_bytes, cfg) {
                Ok(out) => {
                    let out_name = output_filename(&it.name, out.out_format);
                    it.status = ItemStatus::Done {
                        out_bytes: Arc::from(out.bytes),
                        out_format: out.out_format,
                        out_name,
                        elapsed_ms: out.elapsed_ms,
                    };
                }
                Err(err) => it.status = ItemStatus::Error(err),
            }
        }
        for id in ids {
            let _ = self.persist_item_if_enabled(id);
        }
        self.sync_list_items();
    }

    fn start_compression_for(&mut self, ids: Vec<u64>) {
        let generation = self.run_gen;
        let base_cfg = self.config;
        let jobs: Vec<(u64, String, Arc<[u8]>, OptimizeConfig)> = self
            .items
            .iter_mut()
            .filter(|it| ids.contains(&it.id))
            .map(|it| {
                it.status = ItemStatus::Running;
                it.generation = generation;
                let mut cfg = base_cfg;
                if let Some(t) = it.target_fmt {
                    cfg.out_fmt = t;
                }
                (it.id, it.name.clone(), it.orig_bytes.clone(), cfg)
            })
            .collect();

        if jobs.is_empty() {
            return;
        }
        self.sync_list_items();
        let total = jobs.len();
        let title = if total == 1 {
            format!("Optimizing {}", jobs[0].1)
        } else {
            format!("Optimizing {total} images")
        };
        self.status_line = format!("{title}…");

        self.background.tasks.start(
            title,
            move |task| {
                let mut results = Vec::with_capacity(jobs.len());
                for (idx, (id, name, bytes, cfg)) in jobs.into_iter().enumerate() {
                    task.check()?;
                    task.report(
                        Some(idx as f32 / total as f32),
                        format!("{} of {total} — {name}", idx + 1),
                    );
                    let res = optimize_bytes(&bytes, cfg);
                    results.push((id, res));
                }
                task.report(Some(1.0), format!("Finished {total} image(s)"));
                Ok(BatchJobResult { generation, results })
            },
            |app, outcome, tx| match outcome {
                Outcome::Finished(batch) => {
                    let mut ok_count = 0usize;
                    let mut fail_count = 0usize;
                    let mut orig_total = 0usize;
                    let mut opt_total = 0usize;
                    let mut completed_ids = Vec::new();
                    for (id, res) in batch.results {
                        if let Some(item) = app
                            .items
                            .iter_mut()
                            .find(|it| it.id == id && it.generation == batch.generation)
                        {
                            match res {
                                Ok(out) => {
                                    ok_count += 1;
                                    orig_total += item.orig_bytes.len();
                                    opt_total += out.bytes.len();
                                    let out_name = output_filename(&item.name, out.out_format);
                                    item.status = ItemStatus::Done {
                                        out_bytes: Arc::from(out.bytes),
                                        out_format: out.out_format,
                                        out_name,
                                        elapsed_ms: out.elapsed_ms,
                                    };
                                    completed_ids.push(id);
                                }
                                Err(err) => {
                                    fail_count += 1;
                                    item.status = ItemStatus::Error(err);
                                }
                            }
                        }
                    }
                    let mut save_warn: Option<String> = None;
                    for id in completed_ids {
                        if let Some(warn) = app.persist_item_if_enabled(id) {
                            save_warn = Some(warn);
                        }
                    }
                    app.sync_list_items();
                    let msg = if let Some(warn) = save_warn {
                        warn
                    } else {
                        batch_status_summary(ok_count, fail_count, 0, orig_total, opt_total)
                    };
                    app.status_line = msg.clone();
                    tx.announce(msg, LiveRegion::Polite);
                }
                Outcome::Cancelled => {
                    for it in &mut app.items {
                        if matches!(it.status, ItemStatus::Running | ItemStatus::Queued) {
                            it.status = ItemStatus::Error("Cancelled".to_owned());
                        }
                    }
                    app.sync_list_items();
                    app.status_line = "Compression cancelled.".to_owned();
                    tx.announce("Compression cancelled", LiveRegion::Polite);
                }
                Outcome::Failed(err) => {
                    app.status_line = format!("Compression failed: {err}");
                    tx.announce(app.status_line.clone(), LiveRegion::Polite);
                }
                Outcome::Panicked(msg) => {
                    app.status_line = format!("Worker panicked: {msg}");
                    tx.announce(app.status_line.clone(), LiveRegion::Polite);
                }
            },
        );
    }

    pub fn save_selected_to(&mut self, dest: PathBuf, tx: &mut Tx) {
        let Some(sel_id) = self.selected_item().map(|i| i.id) else {
            return;
        };
        let Some(item) = self.items.iter_mut().find(|i| i.id == sel_id) else {
            return;
        };
        let ItemStatus::Done { out_bytes, .. } = &item.status else {
            let msg = "Wait for compression to finish before saving.".to_owned();
            self.status_line = msg.clone();
            tx.announce(msg, LiveRegion::Polite);
            return;
        };
        match write_replace_atomic(&dest, out_bytes.as_ref()) {
            Ok(()) => {
                item.saved_to = Some(dest.clone());
                let msg = format!("Saved copy to {}", dest.display());
                self.status_line = msg.clone();
                tx.announce(msg, LiveRegion::Polite);
            }
            Err(err) => {
                let msg = format!("Save failed: {err}");
                self.status_line = msg.clone();
                tx.announce(msg, LiveRegion::Polite);
            }
        }
    }

    /// Copy-only protected batch export into a user-chosen destination folder (M01 / F04).
    /// Never overwrites originals or occupied files; skips unchanged/non-Done items and
    /// rejects stale disk sources and duplicate destinations.
    pub fn export_batch_to_folder(&mut self, dest_dir: PathBuf, tx: &mut Tx) {
        let candidates: Vec<SaveCandidate<'_>> = self
            .items
            .iter()
            .map(|it| match &it.status {
                ItemStatus::Done {
                    out_bytes,
                    out_format,
                    out_name,
                    ..
                } => SaveCandidate {
                    id: it.id,
                    orig_name: &it.name,
                    source_path: it.source_path.as_deref(),
                    source_stamp: it.source_stamp.as_ref(),
                    orig_bytes: it.orig_bytes.as_ref(),
                    out_bytes: Some(out_bytes.clone()),
                    out_name: Some(out_name.as_str()),
                    same_format: *out_format == it.orig_format,
                    is_done: true,
                    is_error: false,
                },
                ItemStatus::Error(_) => SaveCandidate {
                    id: it.id,
                    orig_name: &it.name,
                    source_path: it.source_path.as_deref(),
                    source_stamp: it.source_stamp.as_ref(),
                    orig_bytes: it.orig_bytes.as_ref(),
                    out_bytes: None,
                    out_name: None,
                    same_format: true,
                    is_done: false,
                    is_error: true,
                },
                ItemStatus::Queued | ItemStatus::Running => SaveCandidate {
                    id: it.id,
                    orig_name: &it.name,
                    source_path: it.source_path.as_deref(),
                    source_stamp: it.source_stamp.as_ref(),
                    orig_bytes: it.orig_bytes.as_ref(),
                    out_bytes: None,
                    out_name: None,
                    same_format: true,
                    is_done: false,
                    is_error: false,
                },
            })
            .collect();

        let plan = plan_folder_export(&candidates, &dest_dir);
        let report = execute_folder_export(&plan);
        for (id, dest) in &report.written {
            if let Some(item) = self.items.iter_mut().find(|it| it.id == *id) {
                item.saved_to = Some(dest.clone());
            }
        }
        let msg = report.summary_line();
        self.status_line = msg.clone();
        tx.announce(msg, LiveRegion::Polite);
    }

    pub fn totals(&self) -> (usize, usize, usize, usize) {
        let mut done = 0usize;
        let mut failed = 0usize;
        let mut orig = 0usize;
        let mut opt = 0usize;
        for it in &self.items {
            match &it.status {
                ItemStatus::Done { out_bytes, .. } => {
                    done += 1;
                    orig += it.orig_bytes.len();
                    opt += out_bytes.len();
                }
                ItemStatus::Error(_) => {
                    failed += 1;
                }
                ItemStatus::Queued | ItemStatus::Running => {}
            }
        }
        (done, failed, orig, opt)
    }

    /// Returns previewable bytes for Ruwel's `async_image`:
    /// - Static Android AVD -> SVG via Blood (`libskissa_png.a`)
    /// - Animated SVG / Animated AVD -> deterministic 20fps APNG via `rune-svg` (`animated`)
    ///   so Ruwel plays declarative animated vectors live!
    pub fn preview_bytes_for(bytes: &Arc<[u8]>, fmt: ImageFormat) -> Arc<[u8]> {
        match fmt {
            ImageFormat::Avd => {
                let cfg = OptimizeConfig {
                    mode: OptimizeMode::Lossless,
                    effort: Effort::Fast,
                    out_fmt: OutputFormat::Svg,
                    meta: MetadataFlags::STRIP_ALL,
                };
                if let Ok(svg) = optimize_bytes(bytes, cfg) {
                    return Arc::from(svg.bytes);
                }
            }
            ImageFormat::AnimatedSvg => {
                if let Ok(r) = crate::vector_raster::rasterize_svg(bytes, 256, 20) {
                    return Arc::from(r.png_or_apng);
                }
            }
            ImageFormat::AnimatedAvd => {
                if let Ok(svg) = crate::vector_raster::animated_avd_to_svg(bytes)
                    && let Ok(r) = crate::vector_raster::rasterize_svg(&svg, 256, 20)
                {
                    return Arc::from(r.png_or_apng);
                }
            }
            _ => {}
        }
        bytes.clone()
    }

    pub fn request_for_bytes(
        key: String,
        bytes: Arc<[u8]>,
        animated: bool,
        is_vector: bool,
    ) -> ImageRequest {
        let req = ImageRequest::new(ImageData::Bytes(bytes))
            .scale(Scale::Fit)
            .memory_cache_key(key)
            .animate(animated);
        if is_vector {
            // Rasterize SVG/AVD at crisp Retina resolution (640x640) instead of 1x icon dimensions!
            req.size(SizeSpec::Fixed(Size::new(640, 640)))
        } else {
            req.size(SizeSpec::Original)
        }
    }
}

fn collect_supported_files(path: &Path, out: &mut Vec<PathBuf>) {
    if path.is_file() {
        if is_supported_ext(path) {
            out.push(path.to_path_buf());
        }
    } else if path.is_dir()
        && let Ok(rd) = std::fs::read_dir(path)
    {
        let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        entries.sort();
        for child in entries {
            collect_supported_files(&child, out);
        }
    }
}

fn is_supported_ext(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|ext| {
        matches!(
            ext.to_ascii_lowercase().as_str(),
            "png" | "apng" | "gif" | "jpg" | "jpeg" | "webp" | "svg" | "xml"
        )
    })
}

fn unique_sibling_path(dir: &Path, filename: &str) -> PathBuf {
    let first = dir.join(filename);
    if std::fs::symlink_metadata(&first).is_err() {
        return first;
    }
    let p = Path::new(filename);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("output");
    let ext = p.extension().and_then(|e| e.to_str());
    for n in 2..=9999u32 {
        let candidate_name = match ext {
            Some(e) if !e.is_empty() => format!("{stem}-{n}.{e}"),
            _ => format!("{stem}-{n}"),
        };
        let candidate = dir.join(candidate_name);
        if std::fs::symlink_metadata(&candidate).is_err() {
            return candidate;
        }
    }
    dir.join(format!("{stem}-copy"))
}
