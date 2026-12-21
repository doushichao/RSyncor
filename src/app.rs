use gpui_kit::StatefulInteractiveElement;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::diff::{Diff, DiffFile, DiffState};
use gpui_kit::component::input::{
    Editor, EditorState, GutterStyle, Input, InputEvent, InputState, Textarea, TextareaState,
};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::scroll::{ScrollableElement, ScrollbarMode};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::theme::{Theme, ThemeMode};
use gpui_kit::component::*;
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::config::{AppConfig, DEFAULT_TIMEOUT_SECS, ProjectConfig, RsyncOptions};
use crate::icons::AppIcon;
use crate::logger;
use crate::sync::{
    ChangeItem, ChangeOp, SharedLogs, preview_dry_run_command, preview_sync_all_command,
    preview_sync_selected_command, run_diff, run_dry_run, run_sync, run_sync_all,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
// ── App State ────────────────────────────────────────────────────

pub struct AppView {
    config: AppConfig,
    selected_project: Option<usize>,
    changes: Arc<Mutex<Vec<ChangeItem>>>,
    logs: SharedLogs,
    diff_content: Arc<Mutex<Option<String>>>,
    diff_loading: Arc<Mutex<bool>>,
    comparing: Arc<Mutex<bool>>,
    syncing_selected: Arc<Mutex<bool>>,
    syncing_all: Arc<Mutex<bool>>,
    cancel_request: Arc<AtomicBool>,
    server_checks: Arc<Mutex<Vec<(String, bool)>>>,
    scan_generation: Arc<Mutex<u64>>,
    diff_generation: Arc<Mutex<u64>>,
    show_added: Arc<Mutex<bool>>,
    show_modified: Arc<Mutex<bool>>,
    show_deleted: Arc<Mutex<bool>>,
    diff_state: Option<Entity<DiffState>>,
    diff_plain_text: Option<String>,
    diff_soft_wrap: bool,
    output_editor_state: Option<Entity<EditorState>>,
    bwlimit_input_state: Option<Entity<InputState>>,
    timeout_input_state: Option<Entity<InputState>>,
    extra_args_input_state: Option<Entity<InputState>>,
    ignore_input_state: Option<Entity<TextareaState>>,
    options_subscriptions: Vec<Subscription>,
    options_open: bool,
    output_expanded: bool,
    managing: bool,
    has_compared: bool,
    last_log_count: usize,
    last_diff_content: Option<String>,
    last_output_text: String,
}

impl AppView {
    pub fn new() -> Self {
        let config = AppConfig::load();
        let selected = if config.projects.is_empty() {
            None
        } else {
            Some(0)
        };

        let server_checks: Vec<(String, bool)> = selected
            .and_then(|i| config.projects.get(i))
            .map(|p| p.servers.iter().map(|s| (s.clone(), true)).collect())
            .unwrap_or_default();

        Self {
            config,
            selected_project: selected,
            changes: Arc::new(Mutex::new(Vec::new())),
            logs: Arc::new(Mutex::new(Vec::new())),
            diff_content: Arc::new(Mutex::new(None)),
            diff_loading: Arc::new(Mutex::new(false)),
            comparing: Arc::new(Mutex::new(false)),
            syncing_selected: Arc::new(Mutex::new(false)),
            syncing_all: Arc::new(Mutex::new(false)),
            cancel_request: Arc::new(AtomicBool::new(false)),
            server_checks: Arc::new(Mutex::new(server_checks)),
            scan_generation: Arc::new(Mutex::new(0)),
            diff_generation: Arc::new(Mutex::new(0)),
            show_added: Arc::new(Mutex::new(true)),
            show_modified: Arc::new(Mutex::new(true)),
            show_deleted: Arc::new(Mutex::new(true)),
            diff_state: None,
            diff_plain_text: None,
            diff_soft_wrap: true,
            output_editor_state: None,
            bwlimit_input_state: None,
            timeout_input_state: None,
            extra_args_input_state: None,
            ignore_input_state: None,
            options_subscriptions: Vec::new(),
            options_open: false,
            output_expanded: false,
            managing: false,
            has_compared: false,
            last_log_count: 0,
            last_diff_content: None,
            last_output_text: String::new(),
        }
    }
}

// ── Render ───────────────────────────────────────────────────────

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let comparing = *self.comparing.lock().unwrap();
        let syncing_sel = *self.syncing_selected.lock().unwrap();
        let syncing_all = *self.syncing_all.lock().unwrap();
        let any_running = comparing || syncing_sel || syncing_all;
        let cancel_requested = self.cancel_request.load(Ordering::SeqCst);
        let changes = self.changes.lock().unwrap();
        let diff_content = self.diff_content.lock().unwrap();
        let show_added = *self.show_added.lock().unwrap();
        let show_modified = *self.show_modified.lock().unwrap();
        let show_deleted = *self.show_deleted.lock().unwrap();

        let selected_count = changes.iter().filter(|c| c.selected).count();
        let total_count = changes.len();
        let added_count = changes.iter().filter(|c| c.op == ChangeOp::Added).count();
        let modified_count = changes
            .iter()
            .filter(|c| c.op == ChangeOp::Modified)
            .count();
        let deleted_count = changes.iter().filter(|c| c.op == ChangeOp::Deleted).count();

        let filtered: Vec<ChangeItem> = changes
            .iter()
            .filter(|c| match c.op {
                ChangeOp::Added => show_added,
                ChangeOp::Modified => show_modified,
                ChangeOp::Deleted => show_deleted,
            })
            .cloned()
            .collect();

        let servers: Vec<String> = self
            .selected_project
            .and_then(|i| self.config.projects.get(i))
            .map(|p| p.servers.clone())
            .unwrap_or_default();

        let diff_str = diff_content.clone().unwrap_or_default();
        let diff_loading = *self.diff_loading.lock().unwrap();

        // Parse the diff into DiffState only when the content changed
        if let Some(ref content) = *diff_content
            && !content.is_empty()
            && content != "No differences."
            && !diff_loading
        {
            let changed = self.last_diff_content.as_deref() != Some(content.as_str());
            if changed {
                self.last_diff_content = Some(content.clone());
                match DiffFile::parse(content) {
                    Ok(files) if !files.is_empty() => {
                        self.diff_plain_text = None;
                        if let Some(state) = self.diff_state.clone() {
                            state.update(cx, |state, cx| state.set_files(files, cx));
                        } else {
                            self.diff_state = Some(cx.new(|cx| DiffState::new(files, cx)));
                        }
                    }
                    // Not a parseable patch (e.g. "Binary file — cannot diff", ssh errors)
                    _ => {
                        self.diff_plain_text = Some(content.clone());
                    }
                }
            }
        }

        // Lazily create Options panel inputs while it is open
        let options_project = self
            .selected_project
            .and_then(|i| self.config.projects.get(i))
            .map(|p| p.rsync.clone())
            .unwrap_or_default();
        let options_count = options_project.active_count();
        if self.options_open {
            if self.bwlimit_input_state.is_none() {
                let bw = options_project
                    .bwlimit
                    .filter(|v| *v > 0)
                    .map(|v| v.to_string())
                    .unwrap_or_default();
                let state = cx.new(|cx| {
                    InputState::new(window, cx)
                        .placeholder("e.g. 2000")
                        .default_value(bw)
                });
                let sub = cx.subscribe(&state, |this, _state, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        this.commit_options_from_states(cx);
                        cx.notify();
                    }
                });
                self.bwlimit_input_state = Some(state);
                self.options_subscriptions.push(sub);
            }
            if self.timeout_input_state.is_none() {
                let timeout = options_project.timeout_secs.to_string();
                let state = cx.new(|cx| {
                    InputState::new(window, cx)
                        .placeholder("120")
                        .default_value(timeout)
                });
                let sub = cx.subscribe(&state, |this, _state, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        this.commit_options_from_states(cx);
                        cx.notify();
                    }
                });
                self.timeout_input_state = Some(state);
                self.options_subscriptions.push(sub);
            }
            if self.extra_args_input_state.is_none() {
                let extra = options_project.extra_args.clone();
                let state = cx.new(|cx| {
                    InputState::new(window, cx)
                        .placeholder("e.g. --exclude=.git --partial")
                        .default_value(extra)
                });
                let sub = cx.subscribe(&state, |this, _state, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        this.commit_options_from_states(cx);
                        cx.notify();
                    }
                });
                self.extra_args_input_state = Some(state);
                self.options_subscriptions.push(sub);
            }
            if self.ignore_input_state.is_none() {
                let ignore = options_project.ignore_files.join("\n");
                let state = cx.new(|cx| {
                    TextareaState::new(window, cx)
                        .placeholder("One pattern per line, e.g.\nnode_modules/\n*.log\n.DS_Store")
                        .default_value(ignore)
                });
                let sub = cx.subscribe(&state, |this, _state, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        this.commit_options_from_states(cx);
                        cx.notify();
                    }
                });
                self.ignore_input_state = Some(state);
                self.options_subscriptions.push(sub);
            }
        } else {
            self.bwlimit_input_state = None;
            self.timeout_input_state = None;
            self.extra_args_input_state = None;
            self.ignore_input_state = None;
            self.options_subscriptions.clear();
        }

        let output_logs = self.logs.lock().unwrap();
        let output_log_count = output_logs.len();
        let output_log_entries = output_logs.clone();
        drop(output_logs);

        // Lazily create the output editor state, update only when logs change
        if self.output_editor_state.is_none() {
            self.output_editor_state =
                Some(cx.new(|cx| EditorState::new(window, cx).default_value("")));
        }
        let output_editor = self.output_editor_state.as_ref().unwrap();
        let output_text = output_log_entries
            .iter()
            .map(|e| format!("{}  {}", e.timestamp, e.message))
            .collect::<Vec<_>>()
            .join("\n");
        let new_logs_arrived = output_log_count > self.last_log_count;
        let content_changed = output_text != self.last_output_text;
        if content_changed {
            self.last_output_text = output_text.clone();
            self.last_log_count = output_log_count;
            output_editor.update(cx, |state, cx| {
                state.set_value(output_text.clone(), window, cx);
                // Auto-scroll to bottom only when new logs arrive.
                // set_scroll_y_f64 defers the offset and clamps it against the
                // new content height on the next layout, so a very negative
                // value lands at the bottom.
                if new_logs_arrived {
                    state.set_scroll_y_f64(-1e9, cx);
                }
            });
        }

        let has_project = self.selected_project.is_some();
        let has_servers = {
            let checks = self.server_checks.lock().unwrap();
            servers.iter().any(|server| {
                checks
                    .iter()
                    .any(|(name, checked)| name == server && *checked)
            })
        };
        let has_changes = !changes.is_empty();
        let has_selected = changes.iter().any(|c| c.selected);
        drop(changes);

        let theme = cx.theme().clone();

        let main_area: AnyElement = if self.managing {
            self.render_manage_view(cx).into_any_element()
        } else {
            // Panels are explicitly sized and fixed so neither the file list
            // content nor the Diff content can change the split width. The
            // divider drag still resizes them; a window resize resets the
            // keyed splitter state with fresh widths for the new viewport.
            let viewport_width = window.viewport_size().width;
            let diff_width = (viewport_width - Pixels::from(600.)).max(Pixels::from(200.));
            let split_id = format!("main-panels-{}", viewport_width.as_f32().round() as u32);
            let mut panels = h_resizable(split_id).child(
                resizable_panel()
                    .size(Pixels::from(220.))
                    .size_range(Pixels::from(180.)..Pixels::from(400.))
                    .fixed()
                    .child(self.render_sidebar(cx, &servers)),
            );
            if !has_project {
                panels = panels.child(
                    resizable_panel()
                        .size_range(Pixels::from(300.)..Pixels::MAX)
                        .child(self.render_empty_state(cx)),
                );
            } else {
                panels = panels
                    .child(
                        resizable_panel()
                            .size(Pixels::from(380.))
                            .fixed()
                            .size_range(Pixels::from(220.)..Pixels::MAX)
                            .child(self.render_file_table(
                                &filtered,
                                FileTableState {
                                    selected_count,
                                    total_count,
                                    added_count,
                                    modified_count,
                                    deleted_count,
                                    running: any_running,
                                    has_compared: self.has_compared,
                                },
                                cx,
                            )),
                    )
                    .child(
                        resizable_panel()
                            .size(diff_width)
                            .fixed()
                            .size_range(Pixels::from(200.)..Pixels::MAX)
                            .child(self.render_diff_view(&diff_str, diff_loading, cx)),
                    );
            }

            let vertical_id = if self.output_expanded {
                "main-vertical-expanded"
            } else {
                "main-vertical-collapsed"
            };
            let output_panel = if self.output_expanded {
                resizable_panel()
                    .size(Pixels::from(220.))
                    .size_range(Pixels::from(80.)..Pixels::from(520.))
                    .child(
                        div()
                            .v_flex()
                            .size_full()
                            .child(self.render_output_header(cx, output_log_count))
                            .child(self.render_output_content(output_editor, cx)),
                    )
            } else {
                resizable_panel()
                    .size(Pixels::from(30.))
                    .size_range(Pixels::from(30.)..Pixels::from(30.))
                    .child(self.render_output_header(cx, output_log_count))
            };

            div()
                .flex_1()
                .v_flex()
                .child(
                    v_resizable(vertical_id)
                        .child(
                            resizable_panel()
                                .size(Pixels::from(560.))
                                .size_range(Pixels::from(220.)..Pixels::MAX)
                                .child(div().flex_1().child(panels.into_any_element())),
                        )
                        .child(output_panel)
                        .into_any_element(),
                )
                .into_any_element()
        };

        if self.managing {
            div()
                .v_flex()
                .size_full()
                .bg(theme.background)
                .relative()
                .child(main_area)
        } else {
            div()
                .v_flex()
                .size_full()
                .bg(theme.background)
                .relative()
                .child(self.render_toolbar(
                    ToolbarState {
                        has_project,
                        has_servers,
                        has_changes,
                        has_selected,
                        comparing,
                        syncing_sel,
                        syncing_all,
                        cancel_requested,
                        options_count,
                    },
                    window,
                    cx,
                ))
                .child(main_area)
                .when(self.options_open, |d| {
                    d.child(self.render_options_popover(&theme, &options_project, cx))
                })
        }
    }
}

// ── Empty State ──────────────────────────────────────────────────

impl AppView {
    fn render_empty_state(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let entity = cx.entity().downgrade();
        div()
            .size_full()
            .v_flex()
            .items_center()
            .justify_center()
            .gap_3()
            .child(
                Icon::new(AppIcon::LogoArrows)
                    .size_8()
                    .text_color(theme.primary.opacity(0.5)),
            )
            .child(
                div()
                    .text_color(theme.muted_foreground)
                    .child("No project selected"),
            )
            .child(
                Button::new("empty-manage")
                    .label("Manage Projects")
                    .primary()
                    .on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                        if let Some(entity) = entity.upgrade() {
                            entity.update(cx, |this, cx| {
                                if this.is_busy() {
                                    return;
                                }
                                this.managing = true;
                                this.close_options();
                                cx.notify();
                            });
                        }
                    }),
            )
    }
}

// ── Toolbar ──────────────────────────────────────────────────────

struct ToolbarState {
    has_project: bool,
    has_servers: bool,
    has_changes: bool,
    has_selected: bool,
    comparing: bool,
    syncing_sel: bool,
    syncing_all: bool,
    cancel_requested: bool,
    options_count: usize,
}

impl AppView {
    fn render_toolbar(
        &self,
        state: ToolbarState,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let ToolbarState {
            has_project,
            has_servers,
            has_changes,
            has_selected,
            comparing,
            syncing_sel,
            syncing_all,
            cancel_requested,
            options_count,
        } = state;
        let theme = cx.theme().clone();
        let is_dark = theme.mode.is_dark();
        let any_running = comparing || syncing_sel || syncing_all;

        let compare_handler = self.make_compare_handler(cx);
        let sync_sel_handler = self.make_sync_selected_handler(cx);
        let sync_all_handler = self.make_sync_all_handler(cx);
        let entity_options = cx.entity().downgrade();
        let view_command_handler = self.make_view_command_handler();
        let options_badge = if options_count == 0 {
            "Default".to_string()
        } else {
            format!("{} on", options_count)
        };

        let compare_disabled = !has_project || !has_servers || any_running;
        let mut compare_btn =
            Button::new("compare").label(if comparing { "Comparing..." } else { "Compare" });
        // Disabled primary buttons keep a tinted blue background in gpui-kit,
        // which looks different from the gray disabled style of the other
        // toolbar buttons; drop the primary variant while disabled.
        if !compare_disabled {
            compare_btn = compare_btn.primary();
        }
        compare_btn = compare_btn
            .disabled(compare_disabled)
            .on_click(compare_handler);
        if comparing {
            compare_btn = compare_btn.child(Spinner::new());
        }

        let mut sync_sel_btn = Button::new("sync_sel")
            .label(if syncing_sel {
                "Syncing..."
            } else {
                "Sync Selected"
            })
            .disabled(!has_changes || !has_selected || any_running)
            .on_click(sync_sel_handler);
        if syncing_sel {
            sync_sel_btn = sync_sel_btn.child(Spinner::new());
        }

        let mut sync_all_btn = Button::new("sync_all")
            .label(if syncing_all {
                "Syncing..."
            } else {
                "Sync All"
            })
            .disabled(!has_changes || any_running)
            .on_click(sync_all_handler);
        if syncing_all {
            sync_all_btn = sync_all_btn.child(Spinner::new());
        }

        let cancel_request = self.cancel_request.clone();
        let cancel_entity = cx.entity().downgrade();
        let cancel_handler = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            cancel_request.store(true, Ordering::SeqCst);
            if let Some(entity) = cancel_entity.upgrade() {
                entity.update(cx, |_, cx| cx.notify());
            }
        };
        let cancel_btn = Button::new("cancel-run")
            .label(if cancel_requested {
                "Cancelling..."
            } else {
                "Cancel"
            })
            .danger()
            .disabled(cancel_requested)
            .on_click(cancel_handler);

        div()
            .h_flex()
            .items_center()
            .gap_2()
            .p_2()
            .border_b_1()
            .border_color(theme.border)
            .child(
                Icon::new(AppIcon::LogoArrows)
                    .with_size(Pixels::from(20.))
                    .text_color(theme.primary),
            )
            .child(
                div()
                    .font_weight(FontWeight(500.))
                    .text_color(theme.primary)
                    .child("RSyncor"),
            )
            .child(div().flex_1())
            .child(
                Button::new("rsync-options")
                    .label("Options")
                    .icon(IconName::Settings)
                    .disabled(!has_project || any_running)
                    .selected(self.options_open)
                    .child(
                        div()
                            .px_1()
                            .rounded_full()
                            .bg(theme.accent)
                            .text_color(theme.primary)
                            .text_xs()
                            .font_weight(FontWeight(600.))
                            .child(options_badge),
                    )
                    .on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                        if let Some(entity) = entity_options.upgrade() {
                            entity.update(cx, |this, cx| {
                                if this.options_open {
                                    this.close_options();
                                } else {
                                    this.options_open = true;
                                }
                                cx.notify();
                            });
                        }
                    }),
            )
            .child(
                Button::new("view-rsync-command")
                    .icon(IconName::SquareTerminal)
                    .ghost()
                    .small()
                    .disabled(!has_project || any_running)
                    .tooltip("View rsync command")
                    .on_click(view_command_handler),
            )
            .child(compare_btn)
            .child(sync_sel_btn)
            .child(sync_all_btn)
            .when(any_running, move |d| d.child(cancel_btn))
            .child(
                Button::new("theme-toggle")
                    .label(if is_dark { "☀" } else { "☾" })
                    .on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                        let is_dark = Theme::global(cx).is_dark();
                        let mode = if is_dark {
                            ThemeMode::Light
                        } else {
                            ThemeMode::Dark
                        };
                        Theme::change(mode, None, cx);
                        crate::theme::apply(cx);
                    }),
            )
    }

    fn render_options_popover(
        &self,
        theme: &Theme,
        options: &RsyncOptions,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let entity = cx.entity().downgrade();
        let entity_backdrop = entity.clone();
        let project = self
            .selected_project
            .and_then(|i| self.config.projects.get(i))
            .cloned();

        let bw_text = self
            .bwlimit_input_state
            .as_ref()
            .map(|s| s.read(cx).text().to_string())
            .unwrap_or_default();
        let extra_text = self
            .extra_args_input_state
            .as_ref()
            .map(|s| s.read(cx).text().to_string())
            .unwrap_or_default();
        let ignore_text = self
            .ignore_input_state
            .as_ref()
            .map(|s| s.read(cx).text().to_string())
            .unwrap_or_default();
        let mut preview_options = options.clone();
        preview_options.bwlimit = bw_text.trim().parse::<u32>().ok().filter(|v| *v > 0);
        preview_options.extra_args = extra_text;
        preview_options.ignore_files = parse_ignore_lines(&ignore_text);
        let preview = preview_options.effective_args();
        let preview_text = if preview.is_empty() {
            "No extra arguments (default flags only)".to_string()
        } else {
            preview
        };

        let backdrop = div()
            .id("options-backdrop")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                if let Some(entity) = entity_backdrop.upgrade() {
                    entity.update(cx, |this, cx| {
                        this.close_options();
                        cx.notify();
                    });
                }
            });

        let mut panel = div()
            .occlude()
            .absolute()
            .top(Pixels::from(52.))
            .right(Pixels::from(326.))
            .w(Pixels::from(400.))
            .v_flex()
            .gap_3()
            .p_4()
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .shadow_lg()
            .child(
                div()
                    .v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight(600.))
                            .child("Sync Options"),
                    )
                    .child(div().text_xs().text_color(theme.muted_foreground).child(
                        match project.as_ref() {
                            Some(p) => format!("Per-project options for \"{}\"", p.name),
                            None => "No project selected".to_string(),
                        },
                    )),
            )
            .child(
                div()
                    .v_flex()
                    .gap_1()
                    .child(section_label("SYNC BEHAVIOR", theme))
                    .child(options_switch_row(
                        "opt-delete",
                        "Delete extra files on remote",
                        "--delete",
                        Some("Target files not present locally are removed"),
                        options.delete,
                        theme,
                        {
                            let entity = entity.clone();
                            move |checked: &bool, _: &mut Window, cx: &mut App| {
                                if let Some(entity) = entity.upgrade() {
                                    entity.update(cx, |this, cx| {
                                        this.update_selected_rsync(|rsync| rsync.delete = *checked);
                                        cx.notify();
                                    });
                                }
                            }
                        },
                    ))
                    .child(div().h(Pixels::from(1.)).w_full().bg(theme.border))
                    .child(section_label("TRANSFER & OUTPUT", theme)),
            );

        if let Some(bwlimit_input) = &self.bwlimit_input_state {
            panel = panel.child(
                div()
                    .v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child("Bandwidth limit (KB/s, empty = unlimited)"),
                    )
                    .child(Input::new(bwlimit_input).bordered(true).w_full()),
            );
        }

        if let Some(timeout_input) = &self.timeout_input_state {
            panel = panel.child(
                div()
                    .v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child("Timeout (seconds, default 120)"),
                    )
                    .child(Input::new(timeout_input).bordered(true).w_full()),
            );
        }

        if let Some(ignore_input) = &self.ignore_input_state {
            panel = panel
                .child(div().h(Pixels::from(1.)).w_full().bg(theme.border))
                .child(
                    div()
                        .v_flex()
                        .gap_1()
                        .child(section_label("IGNORE FILES", theme))
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .whitespace_normal()
                                .child(
                                    "One pattern per line, passed to rsync as --exclude=<pattern>",
                                ),
                        )
                        .child(
                            Textarea::new(ignore_input)
                                .bordered(true)
                                .w_full()
                                .h(Pixels::from(96.)),
                        ),
                );
        }

        if let Some(extra_args_input) = &self.extra_args_input_state {
            panel = panel
                .child(div().h(Pixels::from(1.)).w_full().bg(theme.border))
                .child(
                    div()
                        .v_flex()
                        .gap_1()
                        .child(section_label("ADVANCED", theme))
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child("Extra arguments (passed to rsync as written)"),
                        )
                        .child(Input::new(extra_args_input).bordered(true).w_full()),
                );
        }

        let preview_row = div()
            .v_flex()
            .gap_1()
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child("Effective rsync args"),
            )
            .child(
                div()
                    .px_2()
                    .py_1()
                    .rounded(theme.radius)
                    .bg(theme.muted)
                    .text_xs()
                    .text_color(theme.foreground)
                    .child(preview_text),
            );

        let entity_apply = entity.clone();
        let footer = div()
            .h_flex()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child("Saved per project"),
            )
            .child(
                Button::new("options-close")
                    .label("Close")
                    .small()
                    .on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                        if let Some(entity) = entity_apply.upgrade() {
                            entity.update(cx, |this, cx| {
                                this.close_options();
                                cx.notify();
                            });
                        }
                    }),
            );

        let content = panel.child(preview_row).child(footer);

        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .child(backdrop)
            .child(content)
            .into_any_element()
    }

    fn make_view_command_handler(&self) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let selected_project = self.selected_project;
        let config = self.config.clone();
        let server_checks = self.server_checks.clone();
        let changes = self.changes.clone();

        move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            let Some(project) = selected_project.and_then(|i| config.projects.get(i).cloned())
            else {
                return;
            };
            let servers: Vec<String> = project
                .servers
                .iter()
                .filter(|s| {
                    server_checks
                        .lock()
                        .unwrap()
                        .iter()
                        .any(|(n, c)| n == *s && *c)
                })
                .cloned()
                .collect();
            let selected_items: Vec<ChangeItem> = changes
                .lock()
                .unwrap()
                .iter()
                .filter(|c| c.selected)
                .cloned()
                .collect();
            open_rsync_command_dialog(project, servers, selected_items, window, cx);
        }
    }

    fn make_compare_handler(
        &self,
        cx: &mut Context<Self>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let entity = cx.entity().downgrade();
        let comparing = self.comparing.clone();
        let changes = self.changes.clone();
        let logs = self.logs.clone();
        let selected_project = self.selected_project;
        let config = self.config.clone();
        let server_checks = self.server_checks.clone();
        let scan_generation = self.scan_generation.clone();
        let cancel_request = self.cancel_request.clone();

        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            let project = selected_project.and_then(|i| config.projects.get(i).cloned());
            let Some(project) = project else { return };

            let servers: Vec<String> = project
                .servers
                .iter()
                .filter(|s| {
                    server_checks
                        .lock()
                        .unwrap()
                        .iter()
                        .any(|(n, c)| n == *s && *c)
                })
                .cloned()
                .collect();

            if servers.is_empty() {
                return;
            }

            *comparing.lock().unwrap() = true;
            cancel_request.store(false, Ordering::SeqCst);
            if let Some(entity) = entity.upgrade() {
                entity.update(cx, |this, cx| {
                    this.reset_scan_state();
                    cx.notify();
                });
            }
            let scan_token = *scan_generation.lock().unwrap();
            logger::info(&format!(
                "Compare requested for \"{}\" ({} checked server(s))",
                project.name,
                servers.len()
            ));

            let logs = logs.clone();
            let comparing = comparing.clone();
            let changes = changes.clone();
            let entity = entity.clone();
            let scan_generation = scan_generation.clone();
            let args = project.rsync.args();
            let timeout_secs = project.rsync.timeout_secs;
            let project_name = project.name.clone();
            let cancel_for_run = cancel_request.clone();
            let cancel_task = cancel_request.clone();

            cx.spawn(async move |async_cx: &mut AsyncApp| {
                let (result, report) = async_cx
                    .background_executor()
                    .spawn(async move {
                        run_dry_run(
                            &project,
                            &servers,
                            &args,
                            &logs,
                            timeout_secs,
                            cancel_for_run.as_ref(),
                        )
                    })
                    .await;
                cancel_task.store(false, Ordering::SeqCst);
                let count = result.len();
                let still_current = *scan_generation.lock().unwrap() == scan_token;
                *comparing.lock().unwrap() = false;
                if still_current && report.is_completed() {
                    *changes.lock().unwrap() = result;
                    logger::info(&format!(
                        "Compare finished for \"{}\": {} change(s)",
                        project_name, count
                    ));
                    if let Some(entity) = entity.upgrade() {
                        async_cx.update_entity(&entity, |this, cx| {
                            this.has_compared = true;
                            cx.notify();
                        });
                    }
                } else {
                    let reason = if report.cancelled {
                        "cancelled"
                    } else if report.timed_out {
                        "timed out"
                    } else {
                        "state changed"
                    };
                    logger::warn(&format!(
                        "Compare result for \"{}\" discarded ({})",
                        project_name, reason
                    ));
                    if let Some(entity) = entity.upgrade() {
                        async_cx.update_entity(&entity, |_, cx| cx.notify());
                    }
                }
            })
            .detach();
        }
    }

    fn make_sync_selected_handler(
        &self,
        cx: &mut Context<Self>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let entity = cx.entity().downgrade();
        let syncing = self.syncing_selected.clone();
        let changes = self.changes.clone();
        let logs = self.logs.clone();
        let selected_project = self.selected_project;
        let config = self.config.clone();
        let server_checks = self.server_checks.clone();
        let scan_generation = self.scan_generation.clone();
        let cancel_request = self.cancel_request.clone();

        move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            let project = selected_project.and_then(|i| config.projects.get(i).cloned());
            let Some(project) = project else { return };

            let selected_items: Vec<ChangeItem> = {
                changes
                    .lock()
                    .unwrap()
                    .iter()
                    .filter(|c| c.selected)
                    .cloned()
                    .collect()
            };
            if selected_items.is_empty() {
                return;
            }

            let total = changes.lock().unwrap().len();
            let all_selected = selected_items.len() == total;
            let args = project.rsync.args();
            let description = if all_selected {
                format!(
                    "Sync all {} changes in \"{}\" to the checked servers?",
                    total, project.name
                )
            } else {
                format!(
                    "Sync {} selected change(s) in \"{}\" to the checked servers?",
                    selected_items.len(),
                    project.name
                )
            };

            let syncing = syncing.clone();
            let logs = logs.clone();
            let entity = entity.clone();
            let server_checks = server_checks.clone();
            let scan_generation = scan_generation.clone();
            let cancel_request = cancel_request.clone();

            window.open_alert_dialog(cx, move |alert, _, _| {
                let project = project.clone();
                let selected_items = selected_items.clone();
                let args = args.clone();
                let description = description.clone();
                let syncing = syncing.clone();
                let logs = logs.clone();
                let entity = entity.clone();
                let server_checks = server_checks.clone();
                let scan_generation = scan_generation.clone();
                let cancel_request = cancel_request.clone();

                alert
                    .title("Confirm Sync")
                    .description(description)
                    .confirm()
                    .ok_text("Sync")
                    .on_ok(move |_, _, cx| {
                        let servers: Vec<String> = project
                            .servers
                            .iter()
                            .filter(|s| {
                                server_checks
                                    .lock()
                                    .unwrap()
                                    .iter()
                                    .any(|(n, c)| n == *s && *c)
                            })
                            .cloned()
                            .collect();
                        *syncing.lock().unwrap() = true;
                        cancel_request.store(false, Ordering::SeqCst);
                        if let Some(entity) = entity.upgrade() {
                            entity.update(cx, |_, cx| cx.notify());
                        }
                        let logs = logs.clone();
                        let syncing = syncing.clone();
                        let entity = entity.clone();
                        let project = project.clone();
                        let args = args.clone();
                        let scan_token = *scan_generation.lock().unwrap();
                        let scan_generation_finish = scan_generation.clone();
                        if all_selected {
                            let timeout_secs = project.rsync.timeout_secs;
                            let cancel_for_run = cancel_request.clone();
                            let cancel_task = cancel_request.clone();
                            cx.spawn(async move |async_cx: &mut AsyncApp| {
                                let report = async_cx
                                    .background_executor()
                                    .spawn(async move {
                                        run_sync_all(
                                            &project,
                                            &servers,
                                            &args,
                                            &logs,
                                            timeout_secs,
                                            cancel_for_run.as_ref(),
                                        )
                                    })
                                    .await;
                                *syncing.lock().unwrap() = false;
                                cancel_task.store(false, Ordering::SeqCst);
                                let still_current =
                                    *scan_generation_finish.lock().unwrap() == scan_token;
                                if let Some(entity) = entity.upgrade() {
                                    async_cx.update_entity(&entity, |this, cx| {
                                        if still_current && report.is_completed() {
                                            this.clear_comparison_results();
                                        }
                                        cx.notify();
                                    });
                                }
                            })
                            .detach();
                        } else {
                            let selected_items = selected_items.clone();
                            let scan_generation_finish = scan_generation.clone();
                            let timeout_secs = project.rsync.timeout_secs;
                            let cancel_for_run = cancel_request.clone();
                            let cancel_task = cancel_request.clone();
                            cx.spawn(async move |async_cx: &mut AsyncApp| {
                                let report = async_cx
                                    .background_executor()
                                    .spawn(async move {
                                        run_sync(
                                            &project,
                                            &selected_items,
                                            &servers,
                                            &args,
                                            &logs,
                                            timeout_secs,
                                            cancel_for_run.as_ref(),
                                        )
                                    })
                                    .await;
                                *syncing.lock().unwrap() = false;
                                cancel_task.store(false, Ordering::SeqCst);
                                let still_current =
                                    *scan_generation_finish.lock().unwrap() == scan_token;
                                if let Some(entity) = entity.upgrade() {
                                    async_cx.update_entity(&entity, |this, cx| {
                                        if still_current && report.is_completed() {
                                            this.clear_comparison_results();
                                        }
                                        cx.notify();
                                    });
                                }
                            })
                            .detach();
                        }
                        true
                    })
            });
        }
    }

    fn make_sync_all_handler(
        &self,
        cx: &mut Context<Self>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let entity = cx.entity().downgrade();
        let syncing = self.syncing_all.clone();
        let logs = self.logs.clone();
        let selected_project = self.selected_project;
        let config = self.config.clone();
        let server_checks = self.server_checks.clone();
        let scan_generation = self.scan_generation.clone();
        let cancel_request = self.cancel_request.clone();

        move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            let project = selected_project.and_then(|i| config.projects.get(i).cloned());
            let Some(project) = project else { return };

            let args = project.rsync.args();
            let description = format!(
                "Sync all changes in \"{}\" to the checked servers?",
                project.name
            );

            let syncing = syncing.clone();
            let logs = logs.clone();
            let entity = entity.clone();
            let server_checks = server_checks.clone();
            let scan_generation = scan_generation.clone();
            let cancel_request = cancel_request.clone();

            window.open_alert_dialog(cx, move |alert, _, _| {
                let project = project.clone();
                let args = args.clone();
                let description = description.clone();
                let syncing = syncing.clone();
                let logs = logs.clone();
                let entity = entity.clone();
                let server_checks = server_checks.clone();
                let scan_generation = scan_generation.clone();
                let cancel_request = cancel_request.clone();

                alert
                    .title("Confirm Sync All")
                    .description(description)
                    .confirm()
                    .ok_text("Sync All")
                    .on_ok(move |_, _, cx| {
                        let servers: Vec<String> = project
                            .servers
                            .iter()
                            .filter(|s| {
                                server_checks
                                    .lock()
                                    .unwrap()
                                    .iter()
                                    .any(|(n, c)| n == *s && *c)
                            })
                            .cloned()
                            .collect();
                        *syncing.lock().unwrap() = true;
                        cancel_request.store(false, Ordering::SeqCst);
                        if let Some(entity) = entity.upgrade() {
                            entity.update(cx, |_, cx| cx.notify());
                        }
                        let logs = logs.clone();
                        let syncing = syncing.clone();
                        let entity = entity.clone();
                        let project = project.clone();
                        let args = args.clone();
                        let scan_token = *scan_generation.lock().unwrap();
                        let scan_generation_finish = scan_generation.clone();
                        let timeout_secs = project.rsync.timeout_secs;
                        let cancel_for_run = cancel_request.clone();
                        let cancel_task = cancel_request.clone();
                        cx.spawn(async move |async_cx: &mut AsyncApp| {
                            let report = async_cx
                                .background_executor()
                                .spawn(async move {
                                    run_sync_all(
                                        &project,
                                        &servers,
                                        &args,
                                        &logs,
                                        timeout_secs,
                                        cancel_for_run.as_ref(),
                                    )
                                })
                                .await;
                            *syncing.lock().unwrap() = false;
                            cancel_task.store(false, Ordering::SeqCst);
                            let still_current =
                                *scan_generation_finish.lock().unwrap() == scan_token;
                            if let Some(entity) = entity.upgrade() {
                                async_cx.update_entity(&entity, |this, cx| {
                                    if still_current && report.is_completed() {
                                        this.clear_comparison_results();
                                    }
                                    cx.notify();
                                });
                            }
                        })
                        .detach();
                        true
                    })
            });
        }
    }
}

// ── Sidebar ──────────────────────────────────────────────────────

impl AppView {
    fn render_sidebar(&self, cx: &mut Context<Self>, servers: &[String]) -> impl IntoElement {
        let entity = cx.entity().downgrade();
        let theme = cx.theme().clone();
        let managing = self.managing;
        let busy = self.is_busy();
        let entity_manage = entity.clone();

        div()
            .v_flex()
            .size_full()
            .bg(theme.sidebar)
            .text_color(theme.sidebar_foreground)
            .overflow_y_scrollbar()
            .border_color(theme.sidebar_border)
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .pl_3()
                    .pr_2()
                    .py_2()
                    .child(
                        div()
                            .text_color(theme.muted_foreground)
                            .text_xs()
                            .font_medium()
                            .child("PROJECTS"),
                    )
                    .child(
                        Button::new("manage-projects")
                            .icon(IconName::Settings)
                            .ghost()
                            .compact()
                            .xsmall()
                            .text_color(theme.primary)
                            .tooltip("Manage projects")
                            .selected(managing)
                            .disabled(busy)
                            .on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                                if let Some(entity) = entity_manage.upgrade() {
                                    entity.update(cx, |this, cx| {
                                        if this.is_busy() {
                                            return;
                                        }
                                        this.managing = !this.managing;
                                        if this.managing {
                                            this.close_options();
                                        }
                                        cx.notify();
                                    });
                                }
                            }),
                    ),
            )
            .child({
                let entity = entity.clone();
                let config = self.config.clone();
                let selected = self.selected_project;
                let theme = theme.clone();
                div().v_flex().flex_1().pb_2().children(
                    config
                        .projects
                        .iter()
                        .enumerate()
                        .map(move |(i, p)| {
                            let is_selected = selected == Some(i);
                            let entity = entity.clone();
                            let name = p.name.clone();
                            let theme = theme.clone();
                            div()
                                .id(format!("project-{}", i))
                                .h_flex()
                                .items_center()
                                .px_3()
                                .py_1()
                                .cursor_pointer()
                                .when(busy, |d| d.opacity(0.55))
                                .border_l_2()
                                .border_color(if is_selected {
                                    theme.primary
                                } else {
                                    theme.transparent
                                })
                                .bg(if is_selected {
                                    theme.primary.opacity(0.1)
                                } else {
                                    theme.transparent
                                })
                                .text_color(if is_selected {
                                    theme.primary
                                } else {
                                    theme.muted_foreground
                                })
                                .font_weight(if is_selected {
                                    FontWeight(600.)
                                } else {
                                    FontWeight(400.)
                                })
                                .child(name)
                                .on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                                    if let Some(entity) = entity.upgrade() {
                                        entity.update(cx, |this, cx| {
                                            this.select_project(i);
                                            cx.notify();
                                        });
                                    }
                                })
                        })
                        .collect::<Vec<_>>(),
                )
            })
            .child(
                div()
                    .px_3()
                    .pt_2()
                    .pb_1()
                    .text_color(theme.muted_foreground)
                    .text_xs()
                    .font_medium()
                    .child("SERVERS"),
            )
            .child({
                let servers = servers.to_vec();
                let server_checks = self.server_checks.clone();
                let theme = theme.clone();
                let entity = entity.clone();
                div().v_flex().pb_3().children(
                    servers
                        .iter()
                        .enumerate()
                        .map(move |(idx, s)| {
                            let server_checks = server_checks.clone();
                            let s = s.clone();
                            let theme = theme.clone();
                            let entity = entity.clone();
                            let checked = server_checks
                                .lock()
                                .unwrap()
                                .iter()
                                .find(|(n, _)| n == &s)
                                .map(|(_, c)| *c)
                                .unwrap_or(true);
                            let s_display = s.clone();
                            let s_toggle = s.clone();
                            div()
                                .id(format!("server-{}", idx))
                                .h_flex()
                                .items_center()
                                .gap_2()
                                .px_3()
                                .py_1()
                                .text_color(theme.muted_foreground)
                                .when(busy, |d| d.opacity(0.55))
                                .child(
                                    Checkbox::new(format!("server-check-{}", idx))
                                        .checked(checked)
                                        .label(s_display)
                                        .on_click(move |_: &bool, _: &mut Window, cx: &mut App| {
                                            if let Some(entity) = entity.upgrade() {
                                                entity.update(cx, |this, cx| {
                                                    if this.is_busy() {
                                                        return;
                                                    }
                                                    let mut sc = server_checks.lock().unwrap();
                                                    if let Some((_, c)) =
                                                        sc.iter_mut().find(|(n, _)| n == &s_toggle)
                                                    {
                                                        *c = !*c;
                                                    }
                                                    drop(sc);
                                                    this.clear_comparison_results();
                                                    cx.notify();
                                                });
                                            }
                                        }),
                                )
                        })
                        .collect::<Vec<_>>(),
                )
            })
    }
}

// ── Management View ──────────────────────────────────────────────

impl AppView {
    fn render_manage_view(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let entity = cx.entity().downgrade();
        let selected = self.selected_project;
        let config = self.config.clone();

        let header = {
            let entity_back = entity.clone();
            let entity_import = entity.clone();
            let export_projects = config.projects.clone();
            div()
                .h_flex()
                .items_center()
                .justify_between()
                .px_4()
                .py_3()
                .border_b_1()
                .border_color(theme.border)
                .child(
                    div()
                        .v_flex()
                        .gap_1()
                        .child(
                            div()
                                .text_lg()
                                .font_weight(FontWeight(600.))
                                .text_color(theme.foreground)
                                .child("Project Management"),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(theme.muted_foreground)
                                .child("Add, edit and remove projects and their servers"),
                        ),
                )
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .child(
                            Button::new("manage-export")
                                .label("Export")
                                .icon(Icon::new(AppIcon::FileUp))
                                .on_click(
                                    move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                                        open_export_dialog(export_projects.clone(), window, cx);
                                    },
                                ),
                        )
                        .child(
                            Button::new("manage-import")
                                .label("Import")
                                .icon(Icon::new(AppIcon::FileDown))
                                .on_click(
                                    move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                                        open_import_dialog(entity_import.clone(), window, cx);
                                    },
                                ),
                        )
                        .child(
                            Button::new("manage-back")
                                .label("Back")
                                .icon(IconName::ArrowLeft)
                                .on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                                    if let Some(entity) = entity_back.upgrade() {
                                        entity.update(cx, |this, cx| {
                                            this.managing = false;
                                            cx.notify();
                                        });
                                    }
                                }),
                        ),
                )
        };

        let left = {
            let entity = entity.clone();
            let entity_new = entity.clone();
            let theme = theme.clone();
            let projects = config.projects.clone();
            div()
                .v_flex()
                .w(Pixels::from(280.))
                .h_full()
                .border_r_1()
                .border_color(theme.border)
                .bg(theme.sidebar)
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .px_3()
                        .py_2()
                        .child(
                            div()
                                .text_xs()
                                .font_medium()
                                .text_color(theme.muted_foreground)
                                .child("PROJECTS"),
                        )
                        .child(
                            Button::new("manage-add-project")
                                .label("New")
                                .icon(IconName::Plus)
                                .primary()
                                .small()
                                .on_click(
                                    move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                                        open_project_dialog(
                                            entity_new.clone(),
                                            None,
                                            None,
                                            window,
                                            cx,
                                        );
                                    },
                                ),
                        ),
                )
                .child(
                    div()
                        .v_flex()
                        .flex_1()
                        .overflow_y_scrollbar()
                        .pb_2()
                        .children(
                            projects
                                .iter()
                                .enumerate()
                                .map(|(i, p)| {
                                    let is_selected = selected == Some(i);
                                    let entity = entity.clone();
                                    let theme = theme.clone();
                                    let name = p.name.clone();
                                    let local = p.local.clone();
                                    let server_count = p.servers.len();
                                    div()
                                        .id(format!("manage-project-{}", i))
                                        .v_flex()
                                        .gap_1()
                                        .px_3()
                                        .py_2()
                                        .cursor_pointer()
                                        .border_l_2()
                                        .border_color(if is_selected {
                                            theme.primary
                                        } else {
                                            theme.transparent
                                        })
                                        .bg(if is_selected {
                                            theme.primary.opacity(0.1)
                                        } else {
                                            theme.transparent
                                        })
                                        .child(
                                            div()
                                                .font_weight(if is_selected {
                                                    FontWeight(600.)
                                                } else {
                                                    FontWeight(500.)
                                                })
                                                .text_color(if is_selected {
                                                    theme.primary
                                                } else {
                                                    theme.foreground
                                                })
                                                .child(name),
                                        )
                                        .child(
                                            div()
                                                .min_w_0()
                                                .text_xs()
                                                .text_color(theme.muted_foreground)
                                                .whitespace_nowrap()
                                                .text_ellipsis()
                                                .child(local),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.muted_foreground)
                                                .child(format!(
                                                    "{} Server{}",
                                                    server_count,
                                                    if server_count == 1 { "" } else { "s" }
                                                )),
                                        )
                                        .on_click(
                                            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                                                if let Some(entity) = entity.upgrade() {
                                                    entity.update(cx, |this, cx| {
                                                        this.select_project(i);
                                                        cx.notify();
                                                    });
                                                }
                                            },
                                        )
                                })
                                .collect::<Vec<_>>(),
                        ),
                )
        };

        let right: AnyElement = match selected
            .and_then(|i| config.projects.get(i).map(|p| (i, p.clone())))
        {
            Some((i, project)) => {
                let theme = theme.clone();
                let entity = entity.clone();
                let entity_edit = entity.clone();
                let entity_delete = entity.clone();
                let entity_add_server = entity.clone();
                let project_for_edit = project.clone();
                let project_for_delete = project.clone();
                let entity_rows = entity.clone();
                let server_project_name = project.name.clone();

                let row = |label: &'static str, value: String| -> AnyElement {
                    div()
                        .h_flex()
                        .items_start()
                        .gap_3()
                        .py_1()
                        .child(
                            div()
                                .w(Pixels::from(130.))
                                .text_sm()
                                .text_color(theme.muted_foreground)
                                .child(label),
                        )
                        .child(
                            div()
                                .flex_1()
                                .text_sm()
                                .text_color(theme.foreground)
                                .child(value),
                        )
                        .into_any_element()
                };

                div()
                    .v_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_y_scrollbar()
                    .p_4()
                    .gap_4()
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(div().min_w_0().text_ellipsis().whitespace_nowrap().text_lg().font_weight(FontWeight(600.)).text_color(theme.foreground).child(project.name.clone()))
                            .child(
                                div()
                                    .flex_none()
                                    .h_flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        Button::new("manage-edit-project")
                                            .label("Edit")
                                            .icon(AppIcon::Pencil)
                                            .secondary()
                                            .on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                                                open_project_dialog(entity_edit.clone(), Some(i), Some(project_for_edit.clone()), window, cx);
                                            }),
                                    )
                                    .child(
                                        Button::new("manage-delete-project")
                                            .label("Delete")
                                            .icon(AppIcon::Trash)
                                            .danger()
                                            .on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                                                let entity = entity_delete.clone();
                                                let description = format!("Delete project \"{}\"? This cannot be undone.", project_for_delete.name);
                                                window.open_alert_dialog(cx, move |alert, _, _| {
                                                    let entity = entity.clone();
                                                    alert
                                                        .title("Delete Project")
                                                        .description(description.clone())
                                                        .confirm()
                                                        .ok_text("Delete")
                                                        .on_ok(move |_, _, cx| {
                                                            if let Some(entity) = entity.upgrade() {
                                                                entity.update(cx, |this, cx| {
                                                                    this.delete_project(i);
                                                                    cx.notify();
                                                                });
                                                            }
                                                            true
                                                        })
                                                });
                                            }),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .v_flex()
                            .gap_1()
                            .p_3()
                            .rounded(theme.radius_lg)
                            .border_1()
                            .border_color(theme.border)
                            .bg(theme.muted.opacity(0.6))
                            .child(row("Local directory", project.local.clone()))
                            .child(row("Remote directory", project.remote.clone())),
                    )
                    .child(
                        div()
                            .v_flex()
                            .gap_2()
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .justify_between()
                                    .child(div().text_sm().font_weight(FontWeight(600.)).text_color(theme.foreground).child("Servers"))
                                    .child(
                                        div().flex_none().child(
                                            Button::new("manage-add-server")
                                                .icon(IconName::Plus)
                                                .secondary()
                                                .small()
                                                .tooltip("Add server")
                                                .on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                                                    open_server_dialog(entity_add_server.clone(), i, None, String::new(), window, cx);
                                                }),
                                        ),
                                    ),
                            )
                            .when(project.servers.is_empty(), |d| {
                                d.child(
                                    div()
                                        .text_sm()
                                        .text_color(theme.muted_foreground)
                                        .child("No servers configured yet."),
                                )
                            })
                            .children(
                                project.servers.iter().enumerate().map(move |(sidx, server)| {
                                    let entity_edit = entity_rows.clone();
                                    let entity_remove = entity_rows.clone();
                                    let theme = theme.clone();
                                    let server_name = server.clone();
                                    let server_edit = server.clone();
                                    let server_remove = server.clone();
                                    let project_name_for_alert = server_project_name.clone();
                                    div()
                                        .id(format!("manage-server-{}", sidx))
                                        .h_flex()
                                        .items_center()
                                        .justify_between()
                                        .px_3()
                                        .py_2()
                                        .rounded(theme.radius)
                                        .border_1()
                                        .border_color(theme.border)
                                        .bg(theme.background)
                                        .child(
                                            div()
                                                .h_flex()
                                                .items_center()
                                                .gap_2()
                                                .child(div().w_2().h_2().rounded_full().bg(theme.success))
                                                .child(div().text_sm().text_color(theme.foreground).child(server_name)),
                                        )
                                        .child(
                                            div()
                                                .h_flex()
                                                .items_center()
                                                .gap_1()
                                                .child(
                                                    Button::new(format!("manage-edit-server-{}", sidx))
                                                        .icon(AppIcon::Pencil)
                                                        .ghost()
                                                        .small()
                                                        .tooltip("Edit server")
                                                        .on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                                                            open_server_dialog(
                                                                entity_edit.clone(),
                                                                i,
                                                                Some(sidx),
                                                                server_edit.clone(),
                                                                window,
                                                                cx,
                                                            );
                                                        }),
                                                )
                                                .child(
                                                    Button::new(format!("manage-remove-server-{}", sidx))
                                                        .icon(Icon::new(AppIcon::X).text_color(theme.danger))
                                                        .ghost()
                                                        .small()
                                                        .tooltip("Remove server")
                                                        .on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                                                            let entity = entity_remove.clone();
                                                            let server = server_remove.clone();
                                                            let description = format!(
                                                                "Remove server \"{}\" from project \"{}\"?",
                                                                server, project_name_for_alert
                                                            );
                                                            window.open_alert_dialog(cx, move |alert, _, _| {
                                                                let entity = entity.clone();
                                                                let server = server.clone();
                                                                alert
                                                                    .title("Remove Server")
                                                                    .description(description.clone())
                                                                    .confirm()
                                                                    .ok_text("Remove")
                                                                    .on_ok(move |_, _, cx| {
                                                                        if let Some(entity) = entity.upgrade() {
                                                                            entity.update(cx, |this, cx| {
                                                                                this.remove_server_at(i, &server);
                                                                                cx.notify();
                                                                            });
                                                                        }
                                                                        true
                                                                    })
                                                            });
                                                        }),
                                                ),
                                        )
                                }).collect::<Vec<_>>(),
                            ),
                    )
                    .into_any_element()
            }
            None => empty_hint(
                Icon::new(IconName::FileText),
                "Select or create a project to manage it",
                &theme,
            ),
        };

        div()
            .size_full()
            .v_flex()
            .bg(theme.background)
            .child(header)
            .child(div().flex_1().h_flex().child(left).child(right))
    }
}

// ── File Table ───────────────────────────────────────────────────

struct FileTableState {
    selected_count: usize,
    total_count: usize,
    added_count: usize,
    modified_count: usize,
    deleted_count: usize,
    running: bool,
    has_compared: bool,
}

impl AppView {
    fn render_file_table(
        &self,
        filtered: &[ChangeItem],
        state: FileTableState,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let FileTableState {
            selected_count,
            total_count,
            added_count,
            modified_count,
            deleted_count,
            running,
            has_compared,
        } = state;
        let entity = cx.entity().downgrade();
        let show_added = self.show_added.clone();
        let show_modified = self.show_modified.clone();
        let show_deleted = self.show_deleted.clone();
        let changes = self.changes.clone();
        let diff_content = self.diff_content.clone();
        let diff_loading = self.diff_loading.clone();
        let logs = self.logs.clone();
        let selected_project = self.selected_project;
        let config = self.config.clone();
        let server_checks = self.server_checks.clone();
        let diff_generation = self.diff_generation.clone();
        let theme = cx.theme().clone();

        let filtered_arc: Arc<Vec<ChangeItem>> = Arc::new(filtered.to_vec());
        let item_count = filtered_arc.len();

        div()
            .v_flex()
            .w_full()
            .min_w_0()
            .flex_1()
            .when(has_compared, |d| {
                d.child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .px_3()
                        .py_1()
                        .child(filter_chip(
                            "added",
                            Icon::new(IconName::Plus),
                            added_count,
                            show_added.clone(),
                            theme.success,
                            theme.success_foreground,
                            entity.clone(),
                        ))
                        .child(filter_chip(
                            "modified",
                            Icon::new(IconName::Asterisk),
                            modified_count,
                            show_modified.clone(),
                            theme.warning,
                            theme.warning_foreground,
                            entity.clone(),
                        ))
                        .child(filter_chip(
                            "deleted",
                            Icon::new(IconName::Minus),
                            deleted_count,
                            show_deleted.clone(),
                            theme.danger,
                            theme.danger_foreground,
                            entity.clone(),
                        )),
                )
            })
            .child(if running && filtered.is_empty() {
                div()
                    .flex_1()
                    .v_flex()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .child(Spinner::new())
                    .child(
                        div()
                            .text_color(theme.muted_foreground)
                            .child("Scanning files..."),
                    )
                    .into_any_element()
            } else if item_count == 0 {
                if has_compared {
                    empty_hint(
                        Icon::new(IconName::CircleCheck),
                        "No changes detected",
                        &theme,
                    )
                } else {
                    empty_hint(Icon::new(IconName::Search), "Click Compare to scan", &theme)
                }
            } else {
                let rows: Vec<AnyElement> = (0..item_count)
                    .map(|idx| {
                        let items = filtered_arc.clone();
                        let changes = changes.clone();
                        let diff_content = diff_content.clone();
                        let diff_loading = diff_loading.clone();
                        let logs = logs.clone();
                        let config = config.clone();
                        let server_checks = server_checks.clone();
                        let diff_generation = diff_generation.clone();
                        let entity = entity.clone();
                        let filename_for_diff =
                            items.get(idx).map(|i| i.file.clone()).unwrap_or_default();
                        let op_for_diff =
                            items.get(idx).map(|i| i.op).unwrap_or(ChangeOp::Modified);

                        div()
                            .id(format!("file-row-{}", idx))
                            .h_flex()
                            .w_full()
                            .min_w_0()
                            .items_center()
                            .gap_2()
                            .px_3()
                            .py_1()
                            .cursor_pointer()
                            .hover(|d| d.bg(cx.theme().accent.opacity(0.12)))
                            .child(render_file_row_checkbox(
                                idx,
                                changes.clone(),
                                items.clone(),
                                entity.clone(),
                            ))
                            .child(render_file_row_icon(idx, items.clone(), cx))
                            .child(render_file_row_name(idx, items.clone(), cx))
                            .child(
                                div()
                                    .flex_none()
                                    .h_flex()
                                    .items_center()
                                    .justify_end()
                                    .gap_2()
                                    .child(render_file_row_dots(idx, items.clone(), cx))
                                    .child(
                                        div()
                                            .flex_none()
                                            .w(Pixels::from(36.))
                                            .text_right()
                                            .text_color(cx.theme().muted_foreground)
                                            .child(format!("#{}", idx + 1)),
                                    ),
                            )
                            .on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                                let project =
                                    selected_project.and_then(|i| config.projects.get(i).cloned());
                                let Some(project) = project else { return };
                                let servers: Vec<String> = project
                                    .servers
                                    .iter()
                                    .filter(|s| {
                                        server_checks
                                            .lock()
                                            .unwrap()
                                            .iter()
                                            .any(|(n, c)| n == *s && *c)
                                    })
                                    .cloned()
                                    .collect();
                                let server = servers.first().cloned().unwrap_or_default();
                                if server.is_empty() {
                                    return;
                                }
                                let file = filename_for_diff.clone();
                                let logs = logs.clone();
                                let diff_content = diff_content.clone();
                                let diff_loading = diff_loading.clone();
                                let diff_generation = diff_generation.clone();
                                let entity = entity.clone();
                                let generation = {
                                    let mut g = diff_generation.lock().unwrap();
                                    *g = g.wrapping_add(1);
                                    *g
                                };
                                *diff_loading.lock().unwrap() = true;
                                *diff_content.lock().unwrap() = None;
                                if let Some(entity) = entity.upgrade() {
                                    entity.update(cx, |this, cx| {
                                        this.diff_state = None;
                                        this.diff_plain_text = None;
                                        this.last_diff_content = None;
                                        cx.notify();
                                    });
                                }
                                cx.spawn(async move |async_cx: &mut AsyncApp| {
                                    let result = async_cx
                                        .background_executor()
                                        .spawn(async move {
                                            run_diff(&file, op_for_diff, &project, &server, &logs)
                                        })
                                        .await;
                                    let still_current =
                                        *diff_generation.lock().unwrap() == generation;
                                    if still_current {
                                        *diff_content.lock().unwrap() = Some(result);
                                        *diff_loading.lock().unwrap() = false;
                                        if let Some(entity) = entity.upgrade() {
                                            async_cx.update_entity(&entity, |_, cx| cx.notify());
                                        }
                                    }
                                })
                                .detach();
                            })
                            .into_any_element()
                    })
                    .collect();
                div()
                    .id("file-list")
                    .v_flex()
                    .w_full()
                    .flex_1()
                    .min_w_0()
                    .overflow_y_scroll()
                    .overflow_x_hidden()
                    .children(rows)
                    .into_any_element()
            })
            .when(has_compared, |d| {
                d.child(
                    div()
                        .h_flex()
                        .items_center()
                        .px_3()
                        .py_1()
                        .border_t_1()
                        .border_color(theme.border)
                        .text_color(theme.muted_foreground)
                        .child(format!(
                            "{} selected / {} total",
                            selected_count, total_count
                        )),
                )
            })
    }
}

// ── File Row Helpers ─────────────────────────────────────────────

fn render_file_row_checkbox(
    idx: usize,
    changes: Arc<Mutex<Vec<ChangeItem>>>,
    items: Arc<Vec<ChangeItem>>,
    entity: gpui_kit::WeakEntity<AppView>,
) -> impl IntoElement {
    let selected = items.get(idx).map(|i| i.selected).unwrap_or(true);
    div().flex_none().child(
        Checkbox::new(format!("toggle-{}", idx))
            .checked(selected)
            .on_click(move |_: &bool, _: &mut Window, cx: &mut App| {
                cx.stop_propagation();
                if let Ok(mut changes) = changes.lock()
                    && let Some(item) = items.get(idx)
                {
                    let f = item.file.clone();
                    if let Some(c) = changes.iter_mut().find(|c| c.file == f) {
                        c.selected = !c.selected;
                    }
                }
                if let Some(entity) = entity.upgrade() {
                    entity.update(cx, |_, cx| cx.notify());
                }
            }),
    )
}

fn render_file_row_icon(idx: usize, items: Arc<Vec<ChangeItem>>, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let (op_color, icon) = items
        .get(idx)
        .map(|item| {
            let color = match item.op {
                ChangeOp::Added => theme.success,
                ChangeOp::Modified => theme.warning,
                ChangeOp::Deleted => theme.danger,
            };
            (color, item.op.icon())
        })
        .unwrap_or((theme.muted_foreground, Icon::new(AppIcon::Dot)));
    div().flex_none().text_color(op_color).child(icon)
}

fn render_file_row_name(idx: usize, items: Arc<Vec<ChangeItem>>, cx: &App) -> impl IntoElement {
    let theme = cx.theme().clone();
    let filename = items.get(idx).map(|i| i.file.clone()).unwrap_or_default();
    div()
        .flex_1()
        .min_w_0()
        .text_sm()
        .line_height(rems(1.125))
        .whitespace_normal()
        .text_color(theme.foreground)
        .child(filename)
        .into_any_element()
}

fn render_file_row_dots(idx: usize, items: Arc<Vec<ChangeItem>>, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let status: Vec<(String, bool)> = items
        .get(idx)
        .map(|i| i.server_status.clone())
        .unwrap_or_default();
    div().h_flex().justify_end().gap_1().children(
        status
            .iter()
            .map(|(_, has_change)| {
                let color = if *has_change {
                    theme.success
                } else {
                    theme.border
                };
                div().w_2().h_2().rounded_full().bg(color)
            })
            .collect::<Vec<_>>(),
    )
}

// ── Diff View ────────────────────────────────────────────────────

impl AppView {
    fn render_diff_view(
        &self,
        content: &str,
        diff_loading: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let entity = cx.entity().downgrade();
        let soft_wrap = self.diff_soft_wrap;
        let header = div()
            .h_flex()
            .w_full()
            .items_center()
            .justify_between()
            .px_3()
            .py_1()
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child("File Diff"),
            )
            .child(
                Checkbox::new("diff-soft-wrap")
                    .checked(soft_wrap)
                    .label("Wrap lines")
                    .on_click(move |checked: &bool, _: &mut Window, cx: &mut App| {
                        let soft_wrap = *checked;
                        if let Some(entity) = entity.upgrade() {
                            entity.update(cx, |this, cx| {
                                if this.diff_soft_wrap == soft_wrap {
                                    return;
                                }
                                this.diff_soft_wrap = soft_wrap;
                                // Recreate the DiffState from the patch instead of
                                // mutating an existing one in place: the component
                                // does not reliably re-measure rows when only
                                // `soft_wrap` changes, which made the diff blank or
                                // unscrollable after toggling.
                                this.diff_state = None;
                                this.diff_plain_text = None;
                                this.last_diff_content = None;
                                cx.notify();
                            });
                        }
                    }),
            );
        div()
            .v_flex()
            .flex_1()
            .h_full()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .border_l_1()
            .border_color(theme.border)
            .child(header)
            .child(if diff_loading {
                div()
                    .flex_1()
                    .v_flex()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(Spinner::new())
                    .child(
                        div()
                            .text_color(theme.muted_foreground)
                            .child("Loading diff..."),
                    )
                    .into_any_element()
            } else if content.is_empty() {
                empty_hint(
                    Icon::new(IconName::FileText),
                    "Click a file to view diff",
                    &theme,
                )
            } else if content == "No differences." {
                empty_hint(Icon::new(IconName::CircleCheck), "No differences", &theme)
            } else if let Some(text) = self.diff_plain_text.as_ref() {
                div()
                    .id("diff-plain")
                    .flex_1()
                    .w_full()
                    .min_w_0()
                    .min_h_0()
                    .overflow_y_scroll()
                    .when(!soft_wrap, |d| d.overflow_x_scroll())
                    .px_3()
                    .py_2()
                    .child(
                        div()
                            .text_color(theme.foreground)
                            .when(soft_wrap, |d| d.whitespace_normal())
                            .when(!soft_wrap, |d| d.whitespace_nowrap())
                            .child(text.clone()),
                    )
                    .into_any_element()
            } else if let Some(diff) = self.diff_state.as_ref() {
                let mut diff_view = Diff::new(diff).soft_wrap(soft_wrap).size_full();
                if !soft_wrap {
                    diff_view = diff_view.horizontal_scrollbar_mode(ScrollbarMode::Always);
                }
                div()
                    .flex_1()
                    .w_full()
                    .min_w_0()
                    .min_h_0()
                    .child(diff_view)
                    .into_any_element()
            } else {
                empty_hint(
                    Icon::new(IconName::FileText),
                    "Click a file to view diff",
                    &theme,
                )
            })
    }
}

// ── Output Panel ─────────────────────────────────────────────────

impl AppView {
    fn render_output_header(&self, cx: &mut Context<Self>, log_count: usize) -> impl IntoElement {
        let theme = cx.theme();
        let entity = cx.entity().downgrade();
        let expanded = self.output_expanded;
        let chevron = if expanded {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };

        div()
            .id("output-header")
            .h_flex()
            .w_full()
            .items_center()
            .gap_1()
            .h(Pixels::from(30.))
            .px_3()
            .border_t_1()
            .when(expanded, |d| d.border_b_1())
            .border_color(theme.border)
            .text_color(theme.muted_foreground)
            .cursor_pointer()
            .child(Icon::new(chevron).text_sm())
            .child(format!("Output ({})", log_count))
            .child(div().flex_1())
            .child(
                Button::new("open-logs")
                    .icon(IconName::FolderOpen)
                    .ghost()
                    .small()
                    .tooltip("Open logs folder")
                    .on_click(|_: &ClickEvent, _: &mut Window, cx: &mut App| {
                        cx.stop_propagation();
                        let _ = logger::open_log_dir();
                    }),
            )
            .on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                if let Some(entity) = entity.upgrade() {
                    entity.update(cx, |this, cx| {
                        this.output_expanded = !this.output_expanded;
                        cx.notify();
                    });
                }
            })
    }

    fn render_output_content(
        &self,
        output_editor: &Entity<EditorState>,
        cx: &App,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let gutter = GutterStyle::default()
            .with_line_number_color(theme.muted_foreground.opacity(0.65))
            .with_active_line_number_color(theme.muted_foreground.opacity(0.65))
            .with_gap(px(12.));
        div()
            .flex_1()
            .child(
                Editor::new(output_editor)
                    .readonly(true)
                    .bordered(false)
                    .gutter_style(gutter)
                    .h(relative(1.)),
            )
            .into_any_element()
    }
}

// ── Actions ──────────────────────────────────────────────────────

impl AppView {
    /// True while Compare or a Sync operation is running in the background.
    fn is_busy(&self) -> bool {
        *self.comparing.lock().unwrap()
            || *self.syncing_selected.lock().unwrap()
            || *self.syncing_all.lock().unwrap()
    }

    fn select_project(&mut self, index: usize) {
        if self.is_busy() {
            return;
        }
        if index < self.config.projects.len() {
            self.selected_project = Some(index);
            if let Some(project) = self.config.projects.get(index) {
                logger::info(&format!("Project selected: {}", project.name));
            }
            self.close_options();
            self.reset_scan_state();
            self.sync_server_checks();
        }
    }

    fn update_selected_rsync(&mut self, mutate: impl FnOnce(&mut RsyncOptions)) {
        if self.is_busy() {
            return;
        }
        let Some(index) = self.selected_project else {
            return;
        };
        {
            let Some(project) = self.config.projects.get_mut(index) else {
                return;
            };
            mutate(&mut project.rsync);
        }
        self.config.save();
        self.reset_scan_state();
    }

    fn close_options(&mut self) {
        self.options_open = false;
        self.bwlimit_input_state = None;
        self.timeout_input_state = None;
        self.extra_args_input_state = None;
        self.ignore_input_state = None;
        self.options_subscriptions.clear();
    }

    fn commit_options_from_states(&mut self, cx: &mut Context<Self>) {
        if self.is_busy() {
            return;
        }
        let Some(index) = self.selected_project else {
            return;
        };
        let bw_text = self
            .bwlimit_input_state
            .as_ref()
            .map(|s| s.read(cx).text().to_string())
            .unwrap_or_default();
        let timeout_text = self
            .timeout_input_state
            .as_ref()
            .map(|s| s.read(cx).text().to_string())
            .unwrap_or_default();
        let extra_text = self
            .extra_args_input_state
            .as_ref()
            .map(|s| s.read(cx).text().to_string())
            .unwrap_or_default();
        let ignore_text = self
            .ignore_input_state
            .as_ref()
            .map(|s| s.read(cx).text().to_string())
            .unwrap_or_default();

        let bwlimit = bw_text.trim().parse::<u32>().ok().filter(|v| *v > 0);
        let timeout_secs = timeout_text
            .trim()
            .parse::<u64>()
            .ok()
            .filter(|v| *v > 0)
            .unwrap_or(DEFAULT_TIMEOUT_SECS);
        let extra_args = extra_text.trim().to_string();
        let ignore_files = parse_ignore_lines(&ignore_text);

        let changed = {
            let Some(project) = self.config.projects.get_mut(index) else {
                return;
            };
            let changed = project.rsync.bwlimit != bwlimit
                || project.rsync.timeout_secs != timeout_secs
                || project.rsync.extra_args != extra_args
                || project.rsync.ignore_files != ignore_files;
            if changed {
                project.rsync.bwlimit = bwlimit;
                project.rsync.timeout_secs = timeout_secs;
                project.rsync.extra_args = extra_args;
                project.rsync.ignore_files = ignore_files;
            }
            changed
        };
        if changed {
            self.config.save();
            self.reset_scan_state();
        }
    }

    fn import_projects_json(&mut self, text: &str) -> Result<usize, String> {
        if self.is_busy() {
            return Err("Cannot modify projects while a task is running".to_string());
        }
        let imported = AppConfig::projects_from_json(text)?;
        let count = imported.len();
        for mut project in imported {
            if let Some(index) = self
                .config
                .projects
                .iter()
                .position(|p| p.name == project.name)
            {
                // Exports omit rsync options; keep the existing ones in that case.
                if project.rsync == RsyncOptions::default() {
                    project.rsync = self.config.projects[index].rsync.clone();
                }
                self.config.projects[index] = project;
            } else {
                self.config.projects.push(project);
            }
        }
        self.config.save();
        if self.selected_project.is_none() && !self.config.projects.is_empty() {
            self.selected_project = Some(0);
        }
        self.sync_server_checks();
        self.reset_scan_state();
        Ok(count)
    }

    /// Clear file comparison results and any diff currently shown, without
    /// touching the Output log panel. Invalidates in-flight compare/diff jobs.
    fn clear_comparison_results(&mut self) {
        self.changes.lock().unwrap().clear();
        *self.diff_content.lock().unwrap() = None;
        *self.diff_loading.lock().unwrap() = false;
        self.last_diff_content = None;
        self.diff_state = None;
        self.diff_plain_text = None;
        self.has_compared = false;
        *self.scan_generation.lock().unwrap() += 1;
        *self.diff_generation.lock().unwrap() += 1;
    }

    /// Clear per-project scan results; the Output panel is kept as a persistent
    /// log for the whole app session.
    fn reset_scan_state(&mut self) {
        self.clear_comparison_results();
    }

    /// Rebuild the server checkbox list for the selected project.
    fn sync_server_checks(&mut self) {
        let servers = self
            .selected_project
            .and_then(|i| self.config.projects.get(i))
            .map(|p| p.servers.clone())
            .unwrap_or_default();
        let mut sc = self.server_checks.lock().unwrap();
        sc.clear();
        for s in servers {
            sc.push((s, true));
        }
    }

    fn save_project(
        &mut self,
        index: Option<usize>,
        name: String,
        local: String,
        remote: String,
        servers_text: String,
    ) {
        if self.is_busy() {
            return;
        }
        let servers: Vec<String> = servers_text
            .split(|c: char| c == ',' || c.is_whitespace())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect();
        let rsync = index
            .and_then(|i| self.config.projects.get(i))
            .map(|p| p.rsync.clone())
            .unwrap_or_default();
        let project = ProjectConfig {
            name,
            local,
            remote,
            servers,
            rsync,
        };
        match index {
            Some(i) if i < self.config.projects.len() => {
                self.config.update_project(i, project);
                if self.selected_project == Some(i) {
                    self.reset_scan_state();
                    self.sync_server_checks();
                }
            }
            _ => {
                self.config.add_project(project);
                self.selected_project = Some(self.config.projects.len() - 1);
                self.reset_scan_state();
                self.sync_server_checks();
            }
        }
    }

    fn delete_project(&mut self, index: usize) {
        if self.is_busy() {
            return;
        }
        if index >= self.config.projects.len() {
            return;
        }
        let was_selected = self.selected_project == Some(index);
        self.config.remove_project(index);
        self.selected_project = match self.selected_project {
            Some(sel) if sel == index => {
                if self.config.projects.is_empty() {
                    None
                } else {
                    Some(index.min(self.config.projects.len() - 1))
                }
            }
            Some(sel) if sel > index => Some(sel - 1),
            other => other,
        };
        if was_selected {
            self.reset_scan_state();
            self.sync_server_checks();
        }
    }

    fn add_server_at(&mut self, index: usize, server: String) {
        if self.is_busy() {
            return;
        }
        let server = server.trim().to_string();
        if server.is_empty() {
            return;
        }
        let Some(project) = self.config.projects.get_mut(index) else {
            return;
        };
        if project.servers.iter().any(|s| s == &server) {
            return;
        }
        project.servers.push(server.clone());
        self.config.save();
        if self.selected_project == Some(index) {
            self.server_checks.lock().unwrap().push((server, true));
            self.reset_scan_state();
        }
    }

    fn remove_server_at(&mut self, index: usize, server: &str) {
        if self.is_busy() {
            return;
        }
        let Some(project) = self.config.projects.get_mut(index) else {
            return;
        };
        let before = project.servers.len();
        project.servers.retain(|s| s != server);
        if project.servers.len() == before {
            return;
        }
        self.config.save();
        if self.selected_project == Some(index) {
            self.server_checks
                .lock()
                .unwrap()
                .retain(|(s, _)| s != server);
            self.reset_scan_state();
        }
    }

    fn update_server_at(&mut self, project_index: usize, server_index: usize, new_server: String) {
        if self.is_busy() {
            return;
        }
        let new_server = new_server.trim().to_string();
        if new_server.is_empty() {
            return;
        }
        let old_server = {
            let Some(project) = self.config.projects.get_mut(project_index) else {
                return;
            };
            let Some(old) = project.servers.get(server_index).cloned() else {
                return;
            };
            if old == new_server {
                return;
            }
            if project
                .servers
                .iter()
                .enumerate()
                .any(|(i, s)| i != server_index && s == &new_server)
            {
                return;
            }
            project.servers[server_index] = new_server.clone();
            old
        };
        self.config.save();
        if self.selected_project == Some(project_index) {
            let mut sc = self.server_checks.lock().unwrap();
            if let Some(entry) = sc.iter_mut().find(|(name, _)| name == &old_server) {
                entry.0 = new_server;
            }
            drop(sc);
            self.reset_scan_state();
        }
    }
}

fn parse_ignore_lines(text: &str) -> Vec<String> {
    text.lines()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .collect()
}

fn section_label(text: &str, theme: &Theme) -> AnyElement {
    div()
        .text_xs()
        .font_weight(FontWeight(600.))
        .text_color(theme.muted_foreground)
        .child(text.to_string())
        .into_any_element()
}

fn options_switch_row(
    id: &'static str,
    title: &'static str,
    flag: &'static str,
    desc: Option<&'static str>,
    checked: bool,
    theme: &Theme,
    on_click: impl Fn(&bool, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let mut text_col = div()
        .v_flex()
        .gap_1()
        .flex_1()
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight(500.))
                .text_color(theme.foreground)
                .child(title),
        )
        .child(
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(flag),
        );
    if let Some(desc) = desc {
        text_col = text_col.child(
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(desc),
        );
    }
    div()
        .h_flex()
        .items_center()
        .justify_between()
        .gap_3()
        .child(text_col)
        .child(Switch::new(id).checked(checked).on_click(on_click))
        .into_any_element()
}

fn command_lines_block(
    title: &str,
    lines: &[String],
    theme: &Theme,
    empty_hint: &str,
) -> AnyElement {
    let mut block = div().v_flex().gap_1().child(section_label(title, theme));
    if lines.is_empty() {
        block = block.child(
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .whitespace_normal()
                .child(empty_hint.to_string()),
        );
    } else {
        for line in lines {
            block = block.child(
                div()
                    .w_full()
                    .px_2()
                    .py_2()
                    .rounded(theme.radius)
                    .bg(theme.muted)
                    .border_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .text_xs()
                            .font_family("Menlo")
                            .text_color(theme.foreground)
                            .whitespace_normal()
                            .child(line.clone()),
                    ),
            );
        }
    }
    block.into_any_element()
}

fn open_rsync_command_dialog(
    project: ProjectConfig,
    servers: Vec<String>,
    selected_items: Vec<ChangeItem>,
    window: &mut Window,
    cx: &mut App,
) {
    let args = project.rsync.args();
    let dry_lines: Vec<String> = servers
        .iter()
        .map(|server| preview_dry_run_command(&project, server, &args))
        .collect();
    let all_lines: Vec<String> = servers
        .iter()
        .map(|server| preview_sync_all_command(&project, server, &args))
        .collect();
    let selected_lines: Vec<String> = if selected_items.is_empty() {
        Vec::new()
    } else {
        servers
            .iter()
            .map(|server| preview_sync_selected_command(&project, &selected_items, server, &args))
            .collect()
    };
    let project_name = project.name.clone();
    let has_servers = !servers.is_empty();

    window.open_dialog(cx, move |dialog, _, cx| {
        let theme = cx.theme().clone();
        let mut body = div().v_flex().gap_3().child(
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .whitespace_normal()
                .child(format!(
                    "Commands for \"{}\" on the currently checked servers. Sync Selected uses the files currently selected in the change list.",
                    project_name
                )),
        );
        if !has_servers {
            body = body.child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child("No servers checked. Check a server in the sidebar to preview commands."),
            );
        } else {
            body = body
                .child(command_lines_block("Compare (dry-run)", &dry_lines, &theme, ""))
                .child(command_lines_block("Sync All", &all_lines, &theme, ""))
                .child(command_lines_block(
                    "Sync Selected",
                    &selected_lines,
                    &theme,
                    "No selected changes. Run Compare and select files to preview this command.",
                ));
        }

        dialog
            .title("Rsync Commands")
            .w(Pixels::from(720.))
            .child(body)
            .footer(
                div().h_flex().justify_end().child(
                    Button::new("close-rsync-commands")
                        .label("Close")
                        .on_click(|_, window, cx| window.close_dialog(cx)),
                ),
            )
    });
}

fn form_field(label: &str, input: &Entity<InputState>, theme: &Theme) -> AnyElement {
    div()
        .v_flex()
        .gap_1()
        .child(
            div()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(label.to_string()),
        )
        .child(Input::new(input).bordered(true))
        .into_any_element()
}

fn open_export_dialog(projects: Vec<ProjectConfig>, window: &mut Window, cx: &mut App) {
    let json = AppConfig::export_projects_json(&projects);
    let state = cx.new(|cx| TextareaState::new(window, cx).default_value(json));

    window.open_dialog(cx, move |dialog, _, cx| {
        let theme = cx.theme().clone();
        dialog
            .title("Export Projects")
            .w(Pixels::from(680.))
            .child(
                div().v_flex().gap_2().child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .whitespace_normal()
                        .child("JSON export of all projects. Select and copy the text below to back it up or share it."),
                )
                .child(
                    Textarea::new(&state)
                        .readonly(true)
                        .bordered(true)
                        .w_full()
                        .h(Pixels::from(360.)),
                ),
            )
            .footer(
                div().h_flex().justify_end().child(
                    Button::new("close-export-projects")
                        .label("Close")
                        .on_click(|_, window, cx| window.close_dialog(cx)),
                ),
            )
    });
}

fn open_import_dialog(entity: gpui_kit::WeakEntity<AppView>, window: &mut Window, cx: &mut App) {
    let placeholder = r#"[
  {
    "name": "my-project",
    "local": "/path/to/local",
    "remote": "/path/on/server",
    "servers": ["user@host"]
  }
]"#;
    let state = cx.new(|cx| {
        TextareaState::new(window, cx)
            .placeholder(placeholder)
            .default_value("")
    });

    window.open_dialog(cx, move |dialog, _, cx| {
        let theme = cx.theme().clone();
        let entity = entity.clone();
        let state = state.clone();
        dialog
            .title("Import Projects")
            .w(Pixels::from(680.))
            .child(
                div()
                    .v_flex()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .whitespace_normal()
                            .child("Paste exported project JSON. Projects with the same name are replaced; new ones are added."),
                    )
                    .child(
                        Textarea::new(&state)
                            .bordered(true)
                            .w_full()
                            .h(Pixels::from(320.)),
                    ),
            )
            .footer(
                div()
                    .h_flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("cancel-import-projects")
                            .label("Cancel")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("confirm-import-projects")
                            .label("Import")
                            .primary()
                            .on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                                let text = state.read(cx).text().to_string();
                                let Some(entity) = entity.upgrade() else { return };
                                let result = entity.update(cx, |this, cx| {
                                    let result = this.import_projects_json(&text);
                                    if result.is_ok() {
                                        cx.notify();
                                    }
                                    result
                                });
                                match result {
                                    Ok(count) => {
                                        window.push_notification(
                                            Notification::success(format!("Imported {} project(s)", count)),
                                            cx,
                                        );
                                        window.close_dialog(cx);
                                    }
                                    Err(err) => {
                                        window.push_notification(Notification::error(err), cx);
                                    }
                                }
                            }),
                    ),
            )
    });
}

fn open_project_dialog(
    entity: gpui_kit::WeakEntity<AppView>,
    index: Option<usize>,
    initial: Option<ProjectConfig>,
    window: &mut Window,
    cx: &mut App,
) {
    let (name, local, remote, servers) = match initial {
        Some(p) => (p.name, p.local, p.remote, p.servers.join(", ")),
        None => (String::new(), String::new(), String::new(), String::new()),
    };
    let name_input = cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder("Project name")
            .default_value(name)
    });
    let local_input = cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder("/path/to/local/dir")
            .default_value(local)
    });
    let remote_input = cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder("/path/on/server")
            .default_value(remote)
    });
    let servers_input = cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder("user@host1, user@host2")
            .default_value(servers)
    });
    let title = if index.is_some() {
        "Edit Project"
    } else {
        "Add Project"
    };

    window.open_dialog(cx, move |dialog, _, cx| {
        let theme = cx.theme().clone();
        let entity = entity.clone();
        let name_input = name_input.clone();
        let local_input = local_input.clone();
        let remote_input = remote_input.clone();
        let servers_input = servers_input.clone();

        dialog
            .title(title)
            .w(Pixels::from(460.))
            .child(
                div()
                    .v_flex()
                    .gap_3()
                    .child(form_field("Name", &name_input, &theme))
                    .child(form_field("Local directory", &local_input, &theme))
                    .child(form_field("Remote directory", &remote_input, &theme))
                    .child(form_field(
                        "Servers (comma separated)",
                        &servers_input,
                        &theme,
                    )),
            )
            .footer(
                div()
                    .h_flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("cancel-project")
                            .label("Cancel")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("save-project")
                            .label("Save")
                            .primary()
                            .on_click(move |_, window, cx| {
                                let name =
                                    name_input.read(cx).text().to_string().trim().to_string();
                                let local =
                                    local_input.read(cx).text().to_string().trim().to_string();
                                let remote =
                                    remote_input.read(cx).text().to_string().trim().to_string();
                                if name.is_empty() || local.is_empty() || remote.is_empty() {
                                    return;
                                }
                                let servers = servers_input.read(cx).text().to_string();
                                if let Some(entity) = entity.upgrade() {
                                    entity.update(cx, |this, cx| {
                                        this.save_project(index, name, local, remote, servers);
                                        cx.notify();
                                    });
                                }
                                window.close_dialog(cx);
                            }),
                    ),
            )
    });
}

fn open_server_dialog(
    entity: gpui_kit::WeakEntity<AppView>,
    project_index: usize,
    server_index: Option<usize>,
    initial: String,
    window: &mut Window,
    cx: &mut App,
) {
    let server_input = cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder("user@host")
            .default_value(initial)
    });
    let title = if server_index.is_some() {
        "Edit Server"
    } else {
        "Add Server"
    };

    window.open_dialog(cx, move |dialog, _, _| {
        let entity = entity.clone();
        let server_input = server_input.clone();
        dialog
            .title(title)
            .w(Pixels::from(360.))
            .child(Input::new(&server_input).bordered(true))
            .footer(
                div()
                    .h_flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("cancel-server")
                            .label("Cancel")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(Button::new("save-server").label("Save").primary().on_click(
                        move |_, window, cx| {
                            let server =
                                server_input.read(cx).text().to_string().trim().to_string();
                            if server.is_empty() {
                                return;
                            }
                            if let Some(entity) = entity.upgrade() {
                                entity.update(cx, |this, cx| {
                                    match server_index {
                                        Some(sidx) => {
                                            this.update_server_at(project_index, sidx, server)
                                        }
                                        None => this.add_server_at(project_index, server),
                                    }
                                    cx.notify();
                                });
                            }
                            window.close_dialog(cx);
                        },
                    )),
            )
    });
}

fn empty_hint(icon: Icon, text: &str, theme: &Theme) -> AnyElement {
    div()
        .flex_1()
        .v_flex()
        .items_center()
        .justify_center()
        .gap_2()
        .child(
            icon.size_8()
                .text_color(theme.muted_foreground.opacity(0.4)),
        )
        .child(
            div()
                .text_sm()
                .text_color(theme.muted_foreground.opacity(0.75))
                .child(text.to_string()),
        )
        .into_any_element()
}

fn filter_chip(
    id: &'static str,
    icon: Icon,
    count: usize,
    active: Arc<Mutex<bool>>,
    color: Hsla,
    active_foreground: Hsla,
    entity: gpui_kit::WeakEntity<AppView>,
) -> impl IntoElement {
    let is_active = *active.lock().unwrap();
    div()
        .id(format!("filter-{}", id))
        .h_flex()
        .items_center()
        .gap_1()
        .px_2()
        .py_0p5()
        .rounded_md()
        .cursor_pointer()
        .bg(if is_active {
            color
        } else {
            color.opacity(0.15)
        })
        .text_color(if is_active { active_foreground } else { color })
        .child(icon)
        .text_sm()
        .child(format!("{}", count))
        .on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            let mut val = active.lock().unwrap();
            *val = !*val;
            drop(val);
            if let Some(entity) = entity.upgrade() {
                entity.update(cx, |_, cx| cx.notify());
            }
        })
}
