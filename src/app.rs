use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::theme::{Theme, ThemeMode};
use gpui_kit::component::*;
use gpui_kit::prelude::*;
use gpui_kit::StatefulInteractiveElement;
use gpui_kit::*;

use crate::config::{AppConfig, ProjectConfig};
use crate::sync::{
    run_cat_local, run_cat_remote, run_diff, run_dry_run, run_sync, run_sync_all, ChangeItem,
    ChangeOp, LogEntry, LogLevel, SharedLogs,
};
use std::sync::{Arc, Mutex};
use rand::random;
use crate::icons::AppIcon;
// ── App State ────────────────────────────────────────────────────

pub struct AppView {
    config: AppConfig,
    selected_project: Option<usize>,
    changes: Arc<Mutex<Vec<ChangeItem>>>,
    logs: SharedLogs,
    diff_content: Arc<Mutex<Option<String>>>,
    diff_file: Arc<Mutex<Option<String>>>,
    diff_server: Arc<Mutex<Option<String>>>,
    diff_op: Arc<Mutex<Option<ChangeOp>>>,
    comparing: Arc<Mutex<bool>>,
    syncing_selected: Arc<Mutex<bool>>,
    syncing_all: Arc<Mutex<bool>>,
    status_text: Arc<Mutex<String>>,
    server_checks: Arc<Mutex<Vec<(String, bool)>>>,
    filter_text: Arc<Mutex<String>>,
    show_added: Arc<Mutex<bool>>,
    show_modified: Arc<Mutex<bool>>,
    show_deleted: Arc<Mutex<bool>>,
    output_expanded: bool,
    output_scroll_handle: ScrollHandle,
    prev_log_count: usize,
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
            diff_file: Arc::new(Mutex::new(None)),
            diff_server: Arc::new(Mutex::new(None)),
            diff_op: Arc::new(Mutex::new(None)),
            comparing: Arc::new(Mutex::new(false)),
            syncing_selected: Arc::new(Mutex::new(false)),
            syncing_all: Arc::new(Mutex::new(false)),
            status_text: Arc::new(Mutex::new(String::from("Ready"))),
            server_checks: Arc::new(Mutex::new(server_checks)),
            filter_text: Arc::new(Mutex::new(String::new())),
            show_added: Arc::new(Mutex::new(true)),
            show_modified: Arc::new(Mutex::new(true)),
            show_deleted: Arc::new(Mutex::new(true)),
            output_expanded: true,
            output_scroll_handle: ScrollHandle::new(),
            prev_log_count: 0,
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
        let output_expanded = self.output_expanded;
        let changes = self.changes.lock().unwrap();
        let diff_content = self.diff_content.lock().unwrap();
        let diff_file = self.diff_file.lock().unwrap();
        let diff_server = self.diff_server.lock().unwrap();
        let filter_text = self.filter_text.lock().unwrap().clone();
        let show_added = *self.show_added.lock().unwrap();
        let show_modified = *self.show_modified.lock().unwrap();
        let show_deleted = *self.show_deleted.lock().unwrap();

        let selected_count = changes.iter().filter(|c| c.selected).count();
        let total_count = changes.len();
        let added_count = changes.iter().filter(|c| c.op == ChangeOp::Added).count();
        let modified_count = changes.iter().filter(|c| c.op == ChangeOp::Modified).count();
        let deleted_count = changes.iter().filter(|c| c.op == ChangeOp::Deleted).count();

        let filtered: Vec<ChangeItem> = changes
            .iter()
            .filter(|c| match c.op {
                ChangeOp::Added => show_added,
                ChangeOp::Modified => show_modified,
                ChangeOp::Deleted => show_deleted,
            })
            .filter(|c| {
                filter_text.is_empty()
                    || c.file.to_lowercase().contains(&filter_text.to_lowercase())
            })
            .cloned()
            .collect();

        let servers: Vec<String> = self
            .selected_project
            .and_then(|i| self.config.projects.get(i))
            .map(|p| p.servers.clone())
            .unwrap_or_default();

        let diff_str = diff_content.clone().unwrap_or_default();
        let diff_file_str = diff_file.clone().unwrap_or_default();
        let diff_server_str = diff_server.clone().unwrap_or_default();
        let diff_op_str = self.diff_op.lock().unwrap().clone();

        let has_project = self.selected_project.is_some();
        let has_changes = !changes.is_empty();
        let has_selected = changes.iter().any(|c| c.selected);
        drop(changes);

        let output_logs = self.logs.lock().unwrap();
        let output_log_count = output_logs.len();
        let output_log_entries = output_logs.clone();
        drop(output_logs);

        if output_log_count > self.prev_log_count {
            self.output_scroll_handle.scroll_to_bottom();
        }
        self.prev_log_count = output_log_count;

        let theme = cx.theme().clone();

        div()
            .v_flex()
            .size_full()
            .bg(theme.background)
            .child(self.render_toolbar(has_project, has_changes, has_selected, comparing, syncing_sel, syncing_all, window, cx))
            .child(
                if !has_project {
                    self.render_empty_state(cx).into_any_element()
                } else {
                    div()
                        .flex_1()
                        .v_flex()
                        .child(
                            div().flex_1().child(
                                h_resizable("main-panels")
                                    .child(resizable_panel().size(Pixels::from(280.)).flex_none().child(self.render_sidebar(cx, &servers)))
                                    .child(
                                        resizable_panel()
                                            .child(self.render_file_table(
                                                &filtered, selected_count, total_count,
                                                added_count, modified_count, deleted_count,
                                                any_running, cx,
                                            ))
                                    )
                                    .child(resizable_panel().size(Pixels::from(400.)).flex_none().child(self.render_diff_view(&diff_str, &diff_file_str, &diff_server_str, &diff_op_str, cx)))
                                    .into_any_element()
                            )
                        )
                        .child(
                            div()
                                .v_flex()
                                .child(self.render_output_header(cx, output_log_count))
                                .when(output_expanded, |d| {
                                    d.child(self.render_output_content(cx, &output_log_entries))
                                })
                        )
                        .into_any_element()
                }
            )
    }
}

// ── Empty State ──────────────────────────────────────────────────

impl AppView {
    fn render_empty_state(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .flex_1()
            .v_flex()
            .items_center()
            .justify_center()
            .gap_4()
            .child(div().text_color(theme.muted_foreground).child("RSyncor"))
            .child(div().text_color(theme.muted_foreground).child("Select a project from the sidebar or create one in ~/.config/rsyncor/config.yaml"))
    }
}

// ── Toolbar ──────────────────────────────────────────────────────

impl AppView {
    fn render_toolbar(
        &self,
        has_project: bool,
        has_changes: bool,
        has_selected: bool,
        comparing: bool,
        syncing_sel: bool,
        syncing_all: bool,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let is_dark = theme.mode.is_dark();
        let any_running = comparing || syncing_sel || syncing_all;

        let compare_handler = self.make_compare_handler(cx);
        let sync_sel_handler = self.make_sync_selected_handler(cx);
        let sync_all_handler = self.make_sync_all_handler(cx);

        let mut compare_btn = Button::new("compare")
            .label(if comparing { "Comparing..." } else { "Compare" })
            .disabled(!has_project || any_running)
            .on_click(compare_handler);
        if comparing {
            compare_btn = compare_btn.child(Spinner::new());
        }

        let mut sync_sel_btn = Button::new("sync_sel")
            .label(if syncing_sel { "Syncing..." } else { "Sync Selected" })
            .disabled(!has_changes || !has_selected || any_running)
            .on_click(sync_sel_handler);
        if syncing_sel {
            sync_sel_btn = sync_sel_btn.child(Spinner::new());
        }

        let mut sync_all_btn = Button::new("sync_all")
            .label(if syncing_all { "Syncing..." } else { "Sync All" })
            .disabled(!has_changes || any_running)
            .on_click(sync_all_handler);
        if syncing_all {
            sync_all_btn = sync_all_btn.child(Spinner::new());
        }

        div()
            .h_flex()
            .items_center()
            .gap_2()
            .p_2()
            .border_b_1()
            .border_color(theme.border)
            .child(Icon::new(AppIcon::CloudSync).text_lg().text_color(theme.primary))
            .child(div().font_weight(FontWeight(500.)).text_color(theme.primary).child("RSyncor"))
            .child(div().flex_1())
            .child(compare_btn)
            .child(sync_sel_btn)
            .child(sync_all_btn)
            .child(
                Button::new("theme-toggle")
                    .label(if is_dark { "☀" } else { "☾" })
                    .on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                        let is_dark = Theme::global(cx).is_dark();
                        let mode = if is_dark { ThemeMode::Light } else { ThemeMode::Dark };
                        Theme::change(mode, None, cx);
                    }),
            )
    }

    fn make_compare_handler(
        &self,
        cx: &mut Context<Self>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let entity = cx.entity().downgrade();
        let comparing = self.comparing.clone();
        let status_text = self.status_text.clone();
        let changes = self.changes.clone();
        let logs = self.logs.clone();
        let selected_project = self.selected_project;
        let config = self.config.clone();
        let server_checks = self.server_checks.clone();

        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            let project = selected_project.and_then(|i| config.projects.get(i).cloned());
            let Some(project) = project else { return };

            let servers: Vec<String> = project
                .servers.iter()
                .filter(|s| server_checks.lock().unwrap().iter().any(|(n, c)| n == *s && *c))
                .cloned()
                .collect();

            if servers.is_empty() {
                *status_text.lock().unwrap() = "No servers configured".to_string();
                return;
            }

            *comparing.lock().unwrap() = true;
            *status_text.lock().unwrap() = "Comparing...".to_string();
            logs.lock().unwrap().clear();

            let logs = logs.clone();
            let comparing = comparing.clone();
            let status_text = status_text.clone();
            let changes = changes.clone();
            let entity = entity.clone();

            cx.spawn(async move |async_cx: &mut AsyncApp| {
                let result = async_cx.background_executor().spawn(async move {
                    run_dry_run(&project, &servers, &logs)
                }).await;
                *changes.lock().unwrap() = result;
                *comparing.lock().unwrap() = false;
                *status_text.lock().unwrap() = "Ready".to_string();
                if let Some(entity) = entity.upgrade() {
                    async_cx.update_entity(&entity, |_, _| {});
                }
            }).detach();
        }
    }

    fn make_sync_selected_handler(
        &self,
        cx: &mut Context<Self>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let entity = cx.entity().downgrade();
        let syncing = self.syncing_selected.clone();
        let status_text = self.status_text.clone();
        let changes = self.changes.clone();
        let logs = self.logs.clone();
        let selected_project = self.selected_project;
        let config = self.config.clone();
        let server_checks = self.server_checks.clone();

        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            let project = selected_project.and_then(|i| config.projects.get(i).cloned());
            let Some(project) = project else { return };

            let selected_items: Vec<ChangeItem> = {
                changes.lock().unwrap().iter().filter(|c| c.selected).cloned().collect()
            };
            if selected_items.is_empty() { return; }

            let total = changes.lock().unwrap().len();
            let filter_servers = |p: &ProjectConfig, sc: &Arc<Mutex<Vec<(String, bool)>>>| {
                p.servers.iter().filter(|s| sc.lock().unwrap().iter().any(|(n, c)| n == *s && *c)).cloned().collect::<Vec<_>>()
            };

            if selected_items.len() == total {
                let servers = filter_servers(&project, &server_checks);
                *syncing.lock().unwrap() = true;
                *status_text.lock().unwrap() = "Syncing all...".to_string();
                let logs = logs.clone();
                let syncing = syncing.clone();
                let status_text = status_text.clone();
                let entity = entity.clone();
                cx.spawn(async move |async_cx: &mut AsyncApp| {
                    async_cx.background_executor().spawn(async move { run_sync_all(&project, &servers, &logs); }).await;
                    *syncing.lock().unwrap() = false;
                    *status_text.lock().unwrap() = "Ready".to_string();
                    if let Some(entity) = entity.upgrade() { async_cx.update_entity(&entity, |_, _| {}); }
                }).detach();
                return;
            }

            let servers = filter_servers(&project, &server_checks);
            *syncing.lock().unwrap() = true;
            *status_text.lock().unwrap() = "Syncing selected...".to_string();
            let logs = logs.clone();
            let syncing = syncing.clone();
            let status_text = status_text.clone();
            let entity = entity.clone();
            cx.spawn(async move |async_cx: &mut AsyncApp| {
                async_cx.background_executor().spawn(async move { run_sync(&project, &selected_items, &servers, &logs); }).await;
                *syncing.lock().unwrap() = false;
                *status_text.lock().unwrap() = "Ready".to_string();
                if let Some(entity) = entity.upgrade() { async_cx.update_entity(&entity, |_, _| {}); }
            }).detach();
        }
    }

    fn make_sync_all_handler(
        &self,
        cx: &mut Context<Self>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let entity = cx.entity().downgrade();
        let syncing = self.syncing_all.clone();
        let status_text = self.status_text.clone();
        let logs = self.logs.clone();
        let selected_project = self.selected_project;
        let config = self.config.clone();
        let server_checks = self.server_checks.clone();

        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            let project = selected_project.and_then(|i| config.projects.get(i).cloned());
            let Some(project) = project else { return };

            let servers: Vec<String> = project
                .servers.iter()
                .filter(|s| server_checks.lock().unwrap().iter().any(|(n, c)| n == *s && *c))
                .cloned()
                .collect();

            *syncing.lock().unwrap() = true;
            *status_text.lock().unwrap() = "Syncing all...".to_string();
            let logs = logs.clone();
            let syncing = syncing.clone();
            let status_text = status_text.clone();
            let entity = entity.clone();
            cx.spawn(async move |async_cx: &mut AsyncApp| {
                async_cx.background_executor().spawn(async move { run_sync_all(&project, &servers, &logs); }).await;
                *syncing.lock().unwrap() = false;
                *status_text.lock().unwrap() = "Ready".to_string();
                if let Some(entity) = entity.upgrade() { async_cx.update_entity(&entity, |_, _| {}); }
            }).detach();
        }
    }
}

// ── Sidebar ──────────────────────────────────────────────────────

impl AppView {
    fn render_sidebar(&self, cx: &mut Context<Self>, servers: &[String]) -> impl IntoElement {
        let entity = cx.entity().downgrade();
        let theme = cx.theme().clone();

        div()
            .v_flex()
            .size_full()
            .border_color(theme.border)
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .px_3().py_2()
                    .border_b_1()
                    .border_color(theme.border)
                    .text_color(theme.foreground)
                    .child(Icon::new(IconName::Folder).mr_2())
                    .text_sm()
                    .child("PROJECTS"))
            .child({
                let entity = entity.clone();
                let config = self.config.clone();
                let selected = self.selected_project;
                let theme = theme.clone();
                div().v_flex().flex_1().py_2().children(
                    config.projects.iter().enumerate().map(move |(i, p)| {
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
                            .border_l_2()
                            .border_color(if is_selected { theme.primary } else { hsla(0., 0., 0., 0.) })
                            .bg(if is_selected { theme.primary.opacity(0.1) } else { hsla(0., 0., 0., 0.) })
                            .text_color(if is_selected { theme.primary } else { theme.muted_foreground })
                            .font_weight(if is_selected { FontWeight(600.) } else { FontWeight(400.) })
                            .child(name)
                            .on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                                if let Some(entity) = entity.upgrade() {
                                    entity.update(cx, |this, _cx| { this.select_project(i); });
                                }
                            })
                    }).collect::<Vec<_>>(),
                )
            })
            .child(div().px_3().py_2().text_color(theme.muted_foreground).text_xs().font_medium().child("SERVERS"))
            .child({
                let servers = servers.to_vec();
                let server_checks = self.server_checks.clone();
                let theme = theme.clone();
                let entity = entity.clone();
                div().v_flex().children(
                    servers.iter().enumerate().map(move |(idx, s)| {
                        let server_checks = server_checks.clone();
                        let s = s.clone();
                        let theme = theme.clone();
                        let entity = entity.clone();
                        let checked = server_checks.lock().unwrap().iter().find(|(n, _)| n == &s).map(|(_, c)| *c).unwrap_or(true);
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
                            .child(
                                Checkbox::new(format!("server-check-{}", idx))
                                    .checked(checked)
                                    .on_click(move |_: &bool, _: &mut Window, cx: &mut App| {
                                        let mut sc = server_checks.lock().unwrap();
                                        if let Some((_, c)) = sc.iter_mut().find(|(n, _)| n == &s_toggle) {
                                            *c = !*c;
                                        }
                                        drop(sc);
                                        if let Some(entity) = entity.upgrade() {
                                            entity.update(cx, |_, _| {});
                                        }
                                    }),
                            )
                            .child(s_display)
                    }).collect::<Vec<_>>(),
                )
            })
    }
}

// ── File Table ───────────────────────────────────────────────────

impl AppView {
    fn render_file_table(
        &self,
        filtered: &[ChangeItem],
        selected_count: usize,
        total_count: usize,
        added_count: usize,
        modified_count: usize,
        deleted_count: usize,
        running: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let entity = cx.entity().downgrade();
        let show_added = self.show_added.clone();
        let show_modified = self.show_modified.clone();
        let show_deleted = self.show_deleted.clone();
        let changes = self.changes.clone();
        let diff_content = self.diff_content.clone();
        let diff_file = self.diff_file.clone();
        let diff_server = self.diff_server.clone();
        let diff_op = self.diff_op.clone();
        let logs = self.logs.clone();
        let selected_project = self.selected_project;
        let config = self.config.clone();
        let server_checks = self.server_checks.clone();
        let theme = cx.theme().clone();

        let filtered_arc: Arc<Vec<ChangeItem>> = Arc::new(filtered.to_vec());
        let item_count = filtered_arc.len();

        div()
            .v_flex()
            .flex_1()
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_1p5()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(filter_chip(Icon::new(IconName::Plus), added_count, show_added.clone(), theme.success, entity.clone()))
                    .child(filter_chip(Icon::new(IconName::Asterisk), modified_count, show_modified.clone(), theme.warning, entity.clone()))
                    .child(filter_chip(Icon::new(IconName::Minus), deleted_count, show_deleted.clone(), theme.danger, entity.clone())),
            )
            .child(
                if running && filtered.is_empty() {
                    div().flex_1().v_flex().items_center().justify_center().gap_3()
                        .child(Spinner::new())
                        .child(div().text_color(theme.muted_foreground).child("Scanning files..."))
                        .into_any_element()
                } else if item_count == 0 {
                    div().flex_1().v_flex().items_center().justify_center()
                        .child(div().text_color(theme.muted_foreground).child("No changes detected. Click Compare to scan."))
                        .into_any_element()
                } else {
                    let changes_ref = changes.clone();
                    let diff_content_ref = diff_content.clone();
                    let diff_file_ref = diff_file.clone();
                    let diff_server_ref = diff_server.clone();
                    let diff_op_ref = diff_op.clone();
                    let logs_ref = logs.clone();
                    let config_ref = config.clone();
                    let server_checks_ref = server_checks.clone();
                    let entity_ref = entity.clone();

                    uniform_list("file-list", item_count, move |range, _window, cx| {
                        let items = filtered_arc.clone();
                        let changes = changes_ref.clone();
                        let diff_content = diff_content_ref.clone();
                        let diff_file = diff_file_ref.clone();
                        let diff_server = diff_server_ref.clone();
                        let diff_op = diff_op_ref.clone();
                        let logs = logs_ref.clone();
                        let config = config_ref.clone();
                        let server_checks = server_checks_ref.clone();
                        let entity = entity_ref.clone();

                        range.map(move |idx| {
                            let items = items.clone();
                            let changes = changes.clone();
                            let diff_content = diff_content.clone();
                            let diff_file = diff_file.clone();
                            let diff_server = diff_server.clone();
                            let diff_op = diff_op.clone();
                            let logs = logs.clone();
                            let config = config.clone();
                            let server_checks = server_checks.clone();
                            let entity = entity.clone();

                            div()
                                .id(idx)
                                .h_flex()
                                .items_center()
                                .gap_2()
                                .px_3()
                                .py_1()
                                .cursor_pointer()
                                .hover(|d| d.bg(cx.theme().accent.opacity(0.1)))
                                .child(render_file_row_checkbox(idx, changes.clone(), items.clone()))
                                .child(render_file_row_icon(idx, items.clone(), cx))
                                .child(render_file_row_name(idx, items.clone(), selected_project, config.clone(), server_checks.clone(), diff_content.clone(), diff_file.clone(), diff_server.clone(), diff_op.clone(), logs.clone(), entity.clone(), cx))
                                .child(render_file_row_dots(idx, items.clone(), cx))
                                .child(div().text_color(cx.theme().muted_foreground).child(format!("#{}", idx + 1)))
                                .into_any_element()
                        }).collect::<Vec<_>>()
                    })
                    .flex_1()
                    .into_any_element()
                }
            )
            .child(
                div()
                    .h_flex().items_center().px_3().py_1()
                    .border_t_1().border_color(theme.border)
                    .text_color(theme.muted_foreground)
                    .child(format!("{} selected / {} total", selected_count, total_count)),
            )
    }
}

// ── File Row Helpers ─────────────────────────────────────────────

fn render_file_row_checkbox(idx: usize, changes: Arc<Mutex<Vec<ChangeItem>>>, items: Arc<Vec<ChangeItem>>) -> impl IntoElement {
    let selected = items.get(idx).map(|i| i.selected).unwrap_or(true);
    Checkbox::new(format!("toggle-{}", idx))
        .checked(selected)
        .on_click(move |_: &bool, _: &mut Window, _: &mut App| {
            if let Ok(mut changes) = changes.lock() {
                if let Some(item) = items.get(idx) {
                    let f = item.file.clone();
                    if let Some(c) = changes.iter_mut().find(|c| c.file == f) { c.selected = !c.selected; }
                }
            }
        })
}

fn render_file_row_icon(idx: usize, items: Arc<Vec<ChangeItem>>, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let (op_color, icon) = items.get(idx).map(|item| {
        let color = match item.op { ChangeOp::Added => theme.success, ChangeOp::Modified => theme.warning, ChangeOp::Deleted => theme.danger };
        (color, item.op.icon())
    }).unwrap_or((theme.muted_foreground, Icon::new(AppIcon::Dot)));
    div().text_color(op_color).child(icon)
}

fn render_file_row_name(
    idx: usize, items: Arc<Vec<ChangeItem>>, selected_project: Option<usize>,
    config: AppConfig, server_checks: Arc<Mutex<Vec<(String, bool)>>>,
    diff_content: Arc<Mutex<Option<String>>>, diff_file: Arc<Mutex<Option<String>>>,
    diff_server: Arc<Mutex<Option<String>>>, diff_op: Arc<Mutex<Option<ChangeOp>>>,
    logs: SharedLogs,
    entity: WeakEntity<AppView>, cx: &App,
) -> impl IntoElement {
    let theme = cx.theme().clone();
    let filename = items.get(idx).map(|i| i.file.clone()).unwrap_or_default();
    let op = items.get(idx).map(|i| i.op).unwrap_or(ChangeOp::Modified);
    let filename_diff = filename.clone();

    div()
        .id(format!("file-name-{}", idx))
        .flex_1().text_color(theme.foreground).truncate()
        .child(filename.clone())
        .on_click({
            let filename_diff = filename_diff.clone();
            let project_idx = selected_project;
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                let project = project_idx.and_then(|i| config.projects.get(i).cloned());
                let Some(project) = project else { return };
                let servers: Vec<String> = project.servers.iter()
                    .filter(|s| server_checks.lock().unwrap().iter().any(|(n, c)| n == *s && *c))
                    .cloned().collect();
                let server = servers.first().cloned().unwrap_or_default();
                if server.is_empty() { return; }
                let file = filename_diff.clone();
                let file_for = file.clone();
                let server_for = server.clone();
                let logs = logs.clone();
                let diff_content = diff_content.clone();
                let diff_file = diff_file.clone();
                let diff_server = diff_server.clone();
                let diff_op = diff_op.clone();
                let entity = entity.clone();
                cx.spawn(async move |async_cx: &mut AsyncApp| {
                    let result = match op {
                        ChangeOp::Added => async_cx.background_executor().spawn(async move { run_cat_local(&file, &project, &logs) }).await,
                        ChangeOp::Deleted => async_cx.background_executor().spawn(async move { run_cat_remote(&file, &project, &server, &logs) }).await,
                        ChangeOp::Modified => async_cx.background_executor().spawn(async move { run_diff(&file, &project, &server, &logs) }).await,
                    };
                    *diff_content.lock().unwrap() = Some(result);
                    *diff_file.lock().unwrap() = Some(file_for);
                    *diff_server.lock().unwrap() = Some(server_for);
                    *diff_op.lock().unwrap() = Some(op);
                    if let Some(entity) = entity.upgrade() { async_cx.update_entity(&entity, |_, _| {}); }
                }).detach();
            }
        })
}

fn render_file_row_dots(idx: usize, items: Arc<Vec<ChangeItem>>, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let status: Vec<(String, bool)> = items.get(idx).map(|i| i.server_status.clone()).unwrap_or_default();
    div().h_flex().gap_1().children(
        status.iter().map(|(_, has_change)| {
            let color = if *has_change { theme.success } else { theme.border };
            div().w_2().h_2().rounded_full().bg(color)
        }).collect::<Vec<_>>(),
    )
}

// ── Diff View ────────────────────────────────────────────────────

impl AppView {
    fn render_diff_view(&self, content: &str, file: &str, server: &str, diff_op: &Option<ChangeOp>, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let op_label = match diff_op {
            Some(ChangeOp::Added) => " (added — local)",
            Some(ChangeOp::Deleted) => " (deleted — remote)",
            _ => "",
        };
        div()
            .v_flex().size_full().border_l_1().border_color(theme.border)
            .child(
                div().h_flex().items_center().px_3().py_2().border_b_1().border_color(theme.border)
                    .text_color(theme.foreground)
                    .child(Icon::new(AppIcon::Diff).mr_2())
                    .text_sm()
                    .child(if file.is_empty() { "Diff View".to_string() } else { format!("{} @ {}{}", file, server, op_label) }),
            )
            .child(
                div().flex_1().px_3().py_2().overflow_y_scrollbar()
                    .child(if content.is_empty() || content == "No differences." {
                        div().text_color(theme.muted_foreground).child("Click a file to view content or diff").into_any_element()
                    } else {
                        render_diff_content(content, diff_op, &theme).into_any_element()
                    }),
            )
    }
}

// ── Output Panel ─────────────────────────────────────────────────

impl AppView {
    fn render_output_header(&self, cx: &mut Context<Self>, log_count: usize) -> impl IntoElement {
        let theme = cx.theme();
        let expanded = self.output_expanded;
        let entity = cx.entity().downgrade();
        let chevron = if expanded { IconName::PanelBottom } else { IconName::PanelBottomOpen };

        div()
            .h_flex()
            .items_center()
            .gap_1()
            .px_3()
            .py_1()
            .border_t_1()
            .border_b_1()
            .border_color(theme.border)
            .text_color(theme.muted_foreground)
            .child(
                Button::new("output-toggle")
                    .icon(chevron)
                    .ghost()
                    .compact()
                    .tab_stop(false)
                    .on_click({
                        let entity = entity.clone();
                        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                            if let Some(entity) = entity.upgrade() {
                                entity.update(cx, |this, _| {
                                    this.output_expanded = !this.output_expanded;
                                });
                            }
                        }
                    }),
            )
            .child(format!("Output ({})", log_count))
    }

    fn render_output_content(&self, cx: &mut Context<Self>, log_entries: &[LogEntry]) -> impl IntoElement {
        let theme = cx.theme().clone();
        let scroll_handle = self.output_scroll_handle.clone();
        div()
            .id("output-scroll-area")
            .h(px(120.)).overflow_y_scroll().track_scroll(&scroll_handle).px_3().py_1()
            .font_family("Menlo, Monaco, monospace")
            .children(log_entries.iter().map(|e| render_log_entry(e, &theme)).collect::<Vec<_>>())
    }
}

// ── Actions ──────────────────────────────────────────────────────

impl AppView {
    fn select_project(&mut self, index: usize) {
        if index < self.config.projects.len() {
            self.selected_project = Some(index);
            self.changes.lock().unwrap().clear();
            *self.diff_content.lock().unwrap() = None;
            *self.diff_file.lock().unwrap() = None;
            *self.diff_server.lock().unwrap() = None;
            *self.diff_op.lock().unwrap() = None;
            self.prev_log_count = 0;
            // Initialize server checks for new project
            let servers = &self.config.projects[index].servers;
            let mut sc = self.server_checks.lock().unwrap();
            sc.clear();
            for s in servers {
                sc.push((s.clone(), true));
            }
        }
    }
}

// ── Free Functions ───────────────────────────────────────────────

fn render_diff_content(content: &str, diff_op: &Option<ChangeOp>, theme: &Theme) -> impl IntoElement {
    let default_color = match diff_op {
        Some(ChangeOp::Added) => theme.success,
        Some(ChangeOp::Deleted) => theme.danger,
        _ => theme.muted_foreground,
    };
    div().v_flex().children(content.lines().map(|line| {
        let color = if line.starts_with('+') && !line.starts_with("+++") { theme.success }
        else if line.starts_with('-') && !line.starts_with("---") { theme.danger }
        else if line.starts_with("@@") { theme.primary }
        else { default_color };
        div().text_color(color).font_family("Menlo, Monaco, monospace").child(line.to_string())
    }).collect::<Vec<_>>())
}

fn render_log_entry(entry: &LogEntry, theme: &Theme) -> impl IntoElement {
    let color = match entry.level {
        LogLevel::Info => theme.muted_foreground,
        LogLevel::Command => theme.warning,
        LogLevel::Error => theme.danger,
        LogLevel::Block => theme.muted_foreground,
        LogLevel::Separator => theme.muted_foreground,
    };
    div().h_flex().gap_2()
        .child(div().text_color(theme.muted_foreground).child(entry.timestamp.clone()))
        .child(div().text_color(color).child(entry.message.clone()))
}

fn filter_chip(icon: Icon, count: usize, active: Arc<Mutex<bool>>, color: Hsla, entity: gpui_kit::WeakEntity<AppView>) -> impl IntoElement {
    let is_active = *active.lock().unwrap();
    div()
        .id(format!("filter-{}", random::<u64>()))
        .h_flex()
        .items_center()
        .gap_1()
        .px_2()
        .py_0p5()
        .rounded_md()
        .cursor_pointer()
        .bg(if is_active { color } else { color.opacity(0.15) })
        .text_color(if is_active { gpui_kit::white() } else { color })
        .child(icon)
        .text_sm()
        .child(format!("{}", count))
        .on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            let mut val = active.lock().unwrap();
            *val = !*val;
            drop(val);
            if let Some(entity) = entity.upgrade() {
                entity.update(cx, |_, _| {});
            }
        })
}

fn px(val: f32) -> Length {
    Length::Definite(DefiniteLength::Absolute(AbsoluteLength::Pixels(Pixels::from(val))))
}