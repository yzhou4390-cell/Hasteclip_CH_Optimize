//! The Settings page: a panel of panes on the left, as Clips has its games,
//! and the chosen pane's settings beside it. Panes are grouped by what you're
//! trying to do rather than by codec jargon, and a pane's settings come in
//! groups under headings, each short enough to take in at once (Video's:
//! the picture's size, its motion, the file, and how it's captured).
//! Changes apply (and save) immediately; there's no Save button.
//!
//! Each setting is a row: what it is (and a line on why you'd change it) on the
//! left, the control on the right. In a narrow window the control moves under
//! its label, and the panes move into a menu on the heading. The search looks
//! through every pane: what it finds shows under its group's name, and the
//! panel dims the panes with nothing found. Things that reset or remove come
//! last on their pane.

use crate::ui_kit::Dismissed as _;
use egui::{Align2, Color32, FontId, Pos2, Rect, vec2};

use crate::settings::{self, Container, Encoder, OutputResolution, ShortcutAction, StreamDestination, StreamService};
use crate::theme::{self, W, icon};
use crate::ui_kit::{self, Btn, Choice, ChoiceField, Chosen, Item, Kind, Preset, Row, Seg, ValueField};
use crate::{App, Page, reveal_label, shortcuts};

/// Replay lengths offered as one-click choices (seconds).
pub(crate) const REPLAY_CHOICES: [u32; 8] = [15, 30, 60, 120, 300, 600, 1200, 1800];
/// The lengths a Save clip shortcut offers besides all that's kept (seconds).
const CLIP_LENGTHS: [u32; 7] = [15, 30, 60, 120, 300, 600, 1800];
// Quiet Glass: settings fill the page's available width. A centred max-width
// column looked tidy on a 1042-wide window but left large empty gutters on
// wider displays; the rows now stretch with the window like the other pages.

pub(crate) fn cloud_features_enabled() -> bool {
    std::env::args().any(|a| a == "--enable-cloud" || a == "-enable-cloud")
        || std::env::var("HASTECLIP_ENABLE_CLOUD").is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
}

/// A pane of Settings, as the panel lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Pane {
    #[default]
    Clipping,
    Video,
    /// Going live: where to, and the stream's picture (where it's here:
    /// `capture::STREAMING`).
    Streaming,
    Clips,
    Shortcuts,
    #[cfg(target_os = "macos")]
    Permissions,
    App,
    /// Signing in, the plan (see `account_ui.rs`).
    Account,
    /// The library in the cloud: its room, backing up, what stays on this
    /// computer (see `cloud_ui.rs`).
    Cloud,
}

impl Pane {
    #[cfg(target_os = "macos")]
    pub(crate) const ALL: [Pane; 9] = [Pane::Clipping, Pane::Video, Pane::Streaming, Pane::Clips, Pane::Shortcuts, Pane::Permissions, Pane::App, Pane::Account, Pane::Cloud];
    #[cfg(not(target_os = "macos"))]
    pub(crate) const ALL: [Pane; 8] = [Pane::Clipping, Pane::Video, Pane::Streaming, Pane::Clips, Pane::Shortcuts, Pane::App, Pane::Account, Pane::Cloud];

    /// The panes there are here (Streaming & Voice removed; Account & Cloud gated behind `--enable-cloud` or `HASTECLIP_ENABLE_CLOUD=1`).
    pub(crate) fn here() -> impl Iterator<Item = Pane> {
        let cloud_on = cloud_features_enabled();
        Self::ALL.into_iter().filter(move |p| match p {
            Pane::Streaming => false,
            Pane::Account | Pane::Cloud => cloud_on,
            _ => true,
        })
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Pane::Clipping => "即时回放",
            Pane::Video => "视频",
            Pane::Streaming => "推流",
            Pane::Clips => "片段库",
            Pane::Shortcuts => "快捷键",
            #[cfg(target_os = "macos")]
            Pane::Permissions => "权限",
            Pane::App => "应用",
            Pane::Account => "账号",
            Pane::Cloud => "云存储",
        }
    }

    /// Its icon in the panel (filled, as the library's are).
    fn icon(self) -> &'static str {
        use egui_phosphor::fill as f;
        match self {
            Pane::Clipping => f::TIMER,
            Pane::Video => f::VIDEO_CAMERA,
            Pane::Streaming => f::BROADCAST,
            Pane::Clips => f::FOLDER_SIMPLE,
            Pane::Shortcuts => f::KEYBOARD,
            #[cfg(target_os = "macos")]
            Pane::Permissions => f::SHIELD_CHECK,
            Pane::App => f::APP_WINDOW,
            Pane::Account => f::USER_CIRCLE,
            Pane::Cloud => f::CLOUD,
        }
    }

    /// Its groups, top to bottom: the first goes by the pane's name (on
    /// the heading), the others under their own.
    fn groups(self) -> &'static [&'static str] {
        match self {
            Pane::Clipping => &["Clipping", "Saved sound"],
            Pane::Video => &["Video", "Motion", "File", "Capture"],
            Pane::Streaming => &["Streaming"],
            Pane::Clips => &["Clips", "Screenshots"],
            Pane::Shortcuts => &["Shortcuts"],
            #[cfg(target_os = "macos")]
            Pane::Permissions => &["Permissions"],
            Pane::App => &["App", "About"],
            Pane::Account => &["Account"],
            Pane::Cloud => &["Cloud storage"],
        }
    }
}

/// A group's rows, filtered by the search: each row says its words, and the
/// group shows only matching rows.
pub(crate) struct Filter {
    q: String,
}

impl Filter {
    pub(crate) fn shows(&self, words: &[&str]) -> bool {
        self.q.is_empty() || words.iter().any(|w| w.to_lowercase().contains(&self.q))
    }
}

/// Whether a group has rows the search finds (with nothing typed, whether
/// it's on this system at all).
fn group_matches(name: &str, f: &Filter) -> bool {
    match name {
        "Clipping" => f.shows(&["clip length", "replay buffer duration", "start clipping when hasteclip opens", "auto start", "memory"]) || f.shows(STEAM_WORDS),
        "Video" => f.shows(RESOLUTION_WORDS) || f.shows(SHAPE_WORDS),
        "Motion" => f.shows(FPS_WORDS) || capture::frame_blending() && f.shows(BLEND_WORDS),
        "File" => f.shows(CODEC_WORDS) || f.shows(QUALITY_WORDS) || f.shows(ENCODER_WORDS) || f.shows(FORMAT_WORDS),
        "Capture" => SCREEN_CAPTURE && f.shows(SCREEN_CAPTURE_WORDS),
        "Streaming" => capture::STREAMING && f.shows(STREAM_WORDS),
        "Clips" => f.shows(&["clips folder", "location", "directory", "folder per game", "name clips after what happened", "game events", "osu", "names", "delete", "trash", "permanently", "output", "titles", "recycle", "storage limit", "size limit", "library size", "capacity", "retention", "auto delete", "cleanup", "total size", "容量", "总大小", "上限", "循环删除", "自动删除", "自动清理"]),
        "Screenshots" => capture::SCREENSHOTS && f.shows(&["screenshots", "take a screenshot", "shortcut", "hotkey", "format", "png", "jpg", "jpeg", "copy", "clipboard", "paste", "keyboard"]),
        "Saved sound" => f.shows(&["play a sound when a clip is saved", "sound", "volume", "record the sound", "in clip", "add your own"]),
        "Shortcuts" => f.shows(&["shortcuts", "hotkey", "keyboard", "save clip", "take a screenshot", "start or stop clipping", "start or stop recording", "fullscreen games", "input monitoring", "permission", "system settings"]),
        #[cfg(target_os = "macos")]
        "Permissions" => crate::setup::Need::ALL.iter().any(|n| f.shows(n.words()) || f.shows(&[n.label()])) || f.shows(&["permissions", "privacy", "allow"]),
        "Voice" => f.shows(&["save by voice", "hasteclip that", "speech", "command", "voice samples", "review", "keep", "improve"]),
        "App" => f.shows(&["appearance", "theme", "dark", "light", "system", "open at login", "autostart", "startup", "start with", "start in the tray", "start in the menu bar", "start minimized", "start minimised", "closing the window", "tray", "menu bar", "quit", "discord", "activity", "rich presence"]),
        "About" => f.shows(&["update", "version", "what's new", "license", "licence", "about", "source code", "copyright", "open source", "reset", "defaults"]),
        "Account" => f.shows(crate::account_ui::ACCOUNT_WORDS),
        "Cloud storage" => f.shows(crate::cloud_ui::CLOUD_WORDS),
        _ => false,
    }
}

impl App {
    /// Settings at `pane`, as the panel opens it: the search cleared and
    /// Clip names closed.
    pub(crate) fn open_settings(&mut self, pane: Pane) {
        self.page = Page::Settings;
        self.settings_pane = pane;
        self.settings_query.clear();
        self.naming_open = false;
    }

    pub(crate) fn settings_page(&mut self, ui: &mut egui::Ui) {
        // ⌘F: search.
        if !ui_kit::overlay_open(ui.ctx()) && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F)) {
            ui.memory_mut(|m| m.request_focus(egui::Id::new("settings_search")));
        }
        let f = Filter { q: self.settings_query.trim().to_lowercase() };
        let searching = !f.q.is_empty();
        // The panel where Clips has its own, from the rail's edge (the
        // page's margin is inside it); the pane beside it.
        let full = ui.max_rect();
        let wide = full.width() >= crate::library_view::PANEL_FROM;
        let edge = full.left() - ui_kit::PAGE_MARGIN as f32;
        let panel = Rect::from_min_max(Pos2::new(edge, full.top()), Pos2::new(edge + crate::library_view::PANEL_W, full.bottom()));
        let page = Rect::from_min_max(Pos2::new(if wide { panel.right() + 24.0 } else { full.left() }, full.top()), full.max);
        let mut page_ui = ui.new_child(egui::UiBuilder::new().max_rect(page).layout(egui::Layout::top_down(egui::Align::Min)));
        self.settings_head(&mut page_ui, wide, searching);
        ui_kit::arrive(&mut page_ui, |ui| {
            if self.naming_open && !searching {
                self.naming_page(ui);
            } else {
                self.settings_content(ui, &f);
            }
        });
        if wide {
            let mut panel_ui = ui.new_child(egui::UiBuilder::new().max_rect(panel).layout(egui::Layout::top_down(egui::Align::Min)));
            self.settings_panel(&mut panel_ui, &f);
        }
        self.reset_dialog(ui.ctx());
    }

    /// The panel: the title and search, then the card of panes. While
    /// searching, none is chosen and those with nothing found are dimmed.
    fn settings_panel(&mut self, ui: &mut egui::Ui, f: &Filter) {
        let p = theme::pal(ui);
        let rect = ui.max_rect();
        ui.painter().rect_filled(rect, 0, p.base);
        // As the library's: the card's rows line up with the page title,
        // the same gap below the card as beside it.
        let side = ui_kit::PAGE_MARGIN as f32 - 10.0;
        let inner = Rect::from_min_max(rect.min + vec2(side, 0.0), rect.max - vec2(0.0, side));
        let head = Rect::from_min_size(inner.min, vec2(inner.width(), crate::shell::HEAD_H));
        crate::shell::drag_window_area(ui, Rect::from_min_size(head.min, vec2(70.0, head.height())), "settings_panel_head");
        let title_x = rect.left() + ui_kit::PAGE_MARGIN as f32;
        let mut hui = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(Pos2::new(title_x, head.top()), head.max)).layout(egui::Layout::left_to_right(egui::Align::Center)));
        hui.label(theme::text("设置", 20.0, W::Semibold).color(p.text));
        hui.add_space(6.0);
        hui.allocate_ui(vec2(ui_kit::SEARCH_W.min(hui.available_width()), ui_kit::CONTROL_H), |ui| crate::library_view::search_field(ui, "settings_search", &mut self.settings_query, "搜索设置"));
        let card = Rect::from_min_max(Pos2::new(inner.left(), head.bottom()), inner.max);
        ui.painter().rect_filled(card, ui_kit::CARD_RADIUS, p.raise);
        let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(card.shrink(6.0)).layout(egui::Layout::top_down(egui::Align::Min)));
        cui.spacing_mut().item_spacing.y = 2.0;
        let searching = !f.q.is_empty();
        let locked = self.locked_while();
        for pane in Pane::here() {
            let chosen = !searching && self.settings_pane == pane;
            let found = searching.then(|| pane.groups().iter().any(|g| group_matches(g, f)));
            let lock = if pane == Pane::Video { locked.as_deref() } else { None };
            if pane_row(&mut cui, pane, chosen, found, lock).clicked() {
                self.open_settings(pane);
            }
        }
    }

    /// The heading beside the panel: the pane's name (Video's says it's
    /// locked while capturing), Clip names with the way back, or Results
    /// while searching. Narrow, the panes are in a menu on it, beside the
    /// search.
    fn settings_head(&mut self, ui: &mut egui::Ui, wide: bool, searching: bool) {
        let mut back = false;
        self.page_head_folding(ui, "", |app, ui, tight| {
            let p = theme::pal(ui);
            if app.naming_open && !searching {
                back = Btn::icon(Kind::Ghost, icon::CARET_LEFT).tip("返回  (Esc)").show(ui).clicked();
                ui.label(theme::text("片段命名", 15.0, W::Semibold).color(p.text));
                return;
            }
            let title = if searching { "搜索结果" } else { app.settings_pane.label() };
            if wide {
                ui.label(theme::text(title, 15.0, W::Semibold).color(p.text));
            } else {
                app.pane_menu(ui, title);
                ui.allocate_ui(vec2(ui_kit::SEARCH_W.min(ui.available_width()), ui_kit::CONTROL_H), |ui| crate::library_view::search_field(ui, "settings_search", &mut app.settings_query, "搜索设置"));
            }
            if !searching && app.settings_pane == Pane::Video {
                app.video_lock(ui, tight);
            }
        });
        if back {
            self.naming_open = false;
        }
    }

    /// The panes in a menu on the heading, when the window is too narrow for
    /// the panel.
    fn pane_menu(&mut self, ui: &mut egui::Ui, title: &str) {
        let r = Btn::ghost(title).trail(icon::CARET_DOWN).id("settings_pane_menu").show(ui);
        let searching = !self.settings_query.trim().is_empty();
        let mut picked = None;
        ui_kit::menu_popup(&r, true, 200.0, |ui| {
            for pane in Pane::here() {
                if Item::new(pane.label()).check(!searching && self.settings_pane == pane).show(ui).clicked() {
                    picked = Some(pane);
                }
            }
        });
        if let Some(pane) = picked {
            self.open_settings(pane);
        }
    }

    /// The pane's groups, or what the search finds in every pane, each group
    /// under its name.
    fn settings_content(&mut self, ui: &mut egui::Ui, f: &Filter) {
        let searching = !f.q.is_empty();
        // Each pane keeps its place, and the results theirs.
        let id = if searching { "settings_results".to_owned() } else { format!("settings_{}", self.settings_pane.label()) };
        ui_kit::scroll(ui, &id, |ui| {
            if !searching && self.settings_pane == Pane::Video {
                self.performance_card(ui);
                ui.add_space(4.0);
            }
            if !searching && self.settings_pane == Pane::Video && !self.rec_state.idle() {
                self.locked_banner(ui);
            }
            let avail = ui.available_width();
            let width = avail;
            let pad_x = 0.0;
            ui.horizontal(|ui| {
                if pad_x > 0.0 {
                    ui.add_space(pad_x);
                }
                ui.vertical(|ui| {
                    ui.set_width(width);
                if searching {
                    let found: Vec<&str> = Pane::here().flat_map(|p| p.groups().iter().copied()).filter(|g| group_matches(g, f)).collect();
                    // Video's lock by the first of its groups found, as on its pane's heading.
                    let locked_at = found.iter().position(|g| Pane::Video.groups().contains(g));
                    for (i, name) in found.iter().enumerate() {
                        self.group_head(ui, name, i == 0, locked_at == Some(i));
                        self.settings_group(ui, name, f);
                    }
                    if found.is_empty() {
                        ui.add_space(40.0);
                        ui.vertical_centered(|ui| {
                            let p = theme::pal(ui);
                            ui.label(theme::text(format!("没有找到与“{}”匹配的设置", self.settings_query.trim()), 15.0, W::Semibold).color(p.text));
                            ui.add_space(4.0);
                            ui.label(theme::text("试试搜索帧率、文件夹或快捷键等关键词。", 13.5, W::Regular).color(p.text3));
                        });
                    }
                } else {
                    ui_kit::gap(ui, 4.0);
                    for (i, name) in self.settings_pane.groups().iter().filter(|g| group_matches(g, f)).enumerate() {
                        if i > 0 {
                            self.group_head(ui, name, false, false);
                        }
                        self.settings_group(ui, name, f);
                    }
                }
                ui.add_space(28.0);
                });
            });
        });
    }

    /// Quiet Glass performance card. It only shows a numeric GPU percentage
    /// when the Windows PDH sampler returned a real reading for HasteClip's
    /// own VideoEncode engines; otherwise it shows settings guidance and, if
    /// capture is running, the real encoded/skipped frame counters.
    fn performance_card(&self, ui: &mut egui::Ui) {
        let p = theme::pal(ui);
        let fps = self.settings.fps;
        let high = fps > 60;
        let live = !self.rec_state.idle();
        let load = live.then(crate::gpu_stats::last).flatten();
        let last = live.then(|| self.health.and_then(|h| h.last_second)).flatten();
        let (title, advice) = if high {
            ("高帧率更清晰，也更吃显卡编码器。", "如果边玩边回放时游戏掉帧，优先把帧率降到 60 fps；想保留动态模糊可选「自 120 fps 混合」。")
        } else if self.settings.blend_samples() > 1 {
            ("60 fps + 帧混合：顺滑与负担的平衡档位。", "用比输出更高的帧率取景再融合，让运动更顺滑。若显卡较忙，可先关闭帧混合或把分辨率降到 1080p。")
        } else {
            ("当前档位很轻，适合边玩边回放。", "60 fps 是游戏优先档位，能明显降低显卡编码器负担。需要更清晰可回到 120 fps；需要动态模糊可选「自 120 fps 混合」。")
        };
        let tint = if high { p.warn } else { p.live };
        let accent = if high { p.warn } else { p.primary };
        ui.add_space(4.0);
        egui::Frame::new()
            .fill(theme::mix(p.raise, p.primary, if p.dark { 0.10 } else { 0.055 }))
            .corner_radius(ui_kit::CARD_RADIUS)
            .stroke(egui::Stroke::new(1.0, theme::fade(p.primary, if p.dark { 0.45 } else { 0.25 })))
            .inner_margin(egui::Margin::symmetric(18, 15))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 16.0;
                    let (gauge, _) = ui.allocate_exact_size(vec2(78.0, 78.0), egui::Sense::hover());
                    let c = gauge.center();
                    let r = 31.0;
                    let painter = ui.painter();
                    painter.circle_filled(c, r + 6.0, theme::fade(p.primary, if p.dark { 0.10 } else { 0.07 }));
                    painter.circle_stroke(c, r, egui::Stroke::new(6.0, p.control_h));
                    if let Some(pct) = load {
                        let frac = (pct / 100.0).clamp(0.0, 1.0);
                        let mut pts = Vec::new();
                        let steps = ((frac * 64.0).ceil() as usize).max(2);
                        for i in 0..=steps {
                            let a = -std::f32::consts::FRAC_PI_2 + frac * std::f32::consts::TAU * i as f32 / steps as f32;
                            pts.push(c + vec2(a.cos() * r, a.sin() * r));
                        }
                        if frac > 0.001 {
                            painter.add(egui::Shape::line(pts, egui::Stroke::new(6.0, theme::mix(accent, p.warn, (pct / 100.0).clamp(0.0, 1.0) * 0.7))));
                        }
                        painter.text(c + vec2(0.0, -2.0), Align2::CENTER_CENTER, format!("{pct:.0}%"), theme::font(21.0, W::Bold), p.text);
                        painter.text(c + vec2(0.0, 16.0), Align2::CENTER_CENTER, "GPU 编码负载", theme::font(8.5, W::Medium), p.text2);
                    } else {
                        painter.text(c + vec2(0.0, -4.0), Align2::CENTER_CENTER, if live { icon::HOURGLASS_MEDIUM } else { icon::GAUGE }, FontId::proportional(22.0), accent);
                        painter.text(c + vec2(0.0, 16.0), Align2::CENTER_CENTER, if live { "采样中…" } else { "档位建议" }, theme::font(9.0, W::Medium), p.text2);
                    }
                    ui.vertical(|ui| {
                        ui.set_width((ui.available_width() - 110.0).max(260.0));
                        ui.label(theme::text("性能体检 · 本机实时数据", 10.5, W::Semibold).color(accent));
                        ui.add_space(2.0);
                        ui.label(theme::text(title, 16.0, W::Semibold).color(p.text));
                        ui.add_space(3.0);
                        ui.add(egui::Label::new(theme::text(advice, 12.0, W::Regular).color(p.text2)).wrap());
                        ui.add_space(3.0);
                        let line = if let Some(s) = last {
                            if s.skipped > 0 {
                                format!("刚刚这一秒：编码 {} 帧，跳过 {} 帧。", s.encoded, s.skipped)
                            } else {
                                format!("刚刚这一秒：编码 {} 帧，未跳过帧。", s.encoded)
                            }
                        } else if let Some(pct) = load {
                            format!("HasteClip 自己的视频编码引擎：{pct:.1}% · {} · {}", self.settings.resolution.label(), format!("{fps} fps"))
                        } else if live {
                            "正在采样 GPU 编码统计；这次没读到之前，只显示档位建议。".to_owned()
                        } else {
                            format!("档位预览：{} · {fps} fps · {} · {}。开启回放后显示真实编码负载。", self.settings.resolution.label(), self.settings.encoder.label(), self.settings.encode_perf.label())
                        };
                        ui.add(egui::Label::new(theme::text(line, 11.5, W::Regular).color(if last.is_some_and(|s| s.skipped > 0) { p.warn } else { p.text3 })).wrap());
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                        egui::Frame::new().fill(theme::fade(tint, if p.dark { 0.14 } else { 0.10 })).corner_radius(12).inner_margin(egui::Margin::symmetric(9, 4)).show(ui, |ui| {
                            ui.label(theme::text(if high { "高帧率清晰优先" } else { "游戏优先推荐" }, 10.5, W::Semibold).color(tint));
                        });
                    });
                });
            });
    }

    /// One group's rows, filtered by the search.
    fn settings_group(&mut self, ui: &mut egui::Ui, name: &str, f: &Filter) {
        match name {
            "Clipping" => self.clipping_group(ui, f),
            "Video" => self.video_group(ui, f),
            "Motion" => self.motion_group(ui, f),
            "File" => self.file_group(ui, f),
            "Capture" => self.capture_group(ui, f),
            "Streaming" => self.streaming_group(ui, f),
            "Clips" => self.clips_group(ui, f),
            "Screenshots" => self.screenshots_group(ui, f),
            "Saved sound" => self.sound_group(ui, f),
            "Shortcuts" => self.shortcuts_group(ui, f),
            #[cfg(target_os = "macos")]
            "Permissions" => self.permissions_group(ui, f),
            "Voice" => self.voice_group(ui, f),
            "App" => self.app_group(ui, f),
            "About" => self.about_group(ui, f),
            "Account" => self.account_group(ui, f),
            "Cloud storage" => self.cloud_group(ui, f),
            _ => {}
        }
    }

    /// A group's heading (a pane's first group has the pane's own). `lock`:
    /// Video's lock beside it, saying why.
    fn group_head(&mut self, ui: &mut egui::Ui, name: &str, first: bool, lock: bool) {
        let label = match name {
            "Clipping" => "即时回放",
            "Saved sound" => "保存提示音",
            "Voice" => "语音保存",
            "Video" => "画面",
            "Motion" => "帧率与动态",
            "File" => "编码与文件",
            "Capture" => "捕获方式",
            "Streaming" => "直播推流",
            "Clips" => "片段库",
            "Screenshots" => "截图",
            "Shortcuts" => "快捷键",
            "Permissions" => "权限",
            "App" => "应用",
            "About" => "关于",
            "Account" => "账号",
            "Cloud storage" => "云存储",
            other => other,
        };
        ui_kit::section_head(ui, label, first, |ui| {
            if lock {
                self.video_lock(ui, false);
            }
        });
    }

    /// Video's settings are fixed when capture starts: while capturing, by
    /// its name, the lock and why (`tight`: the lock, why on hover). Stopping
    /// is the clipping bar's, not here too.
    fn video_lock(&self, ui: &mut egui::Ui, tight: bool) {
        let Some(why) = self.locked_while() else { return };
        let p = theme::pal(ui);
        ui.add_space(4.0);
        if tight {
            ui.label(theme::ic(icon::LOCK_SIMPLE, 13.0).color(p.text3)).on_hover_text(why);
        } else {
            ui.label(theme::text(format!("{}  {why}", icon::LOCK_SIMPLE), 12.5, W::Regular).color(p.text3));
        }
    }

    /// A full-width explanation while Video's settings can't be changed:
    /// what is running, why the controls are dimmed, and (for replay alone)
    /// a button that stops it so the user can edit right here.
    fn locked_banner(&mut self, ui: &mut egui::Ui) {
        let p = theme::pal(ui);
        let state = self.rec_state;
        let title = self.locked_while().unwrap_or_default();
        let detail = if state.clipping && !state.recording && !state.streaming {
            "修改画质、帧率等设置前需要先停止即时回放。修改完成后，用右上角按钮重新开启即可。".to_owned()
        } else {
            format!("请先用窗口右上角的状态菜单停止{}，再回来修改。", state.words_zh())
        };
        let can_stop = state.clipping && !state.recording && !state.streaming;
        let mut stop = false;
        ui.add_space(8.0);
        egui::Frame::new().fill(p.raise).corner_radius(8).inner_margin(egui::Margin::symmetric(14, 10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.label(theme::ic(icon::LOCK_SIMPLE, 17.0).color(p.text2));
                ui.vertical(|ui| {
                    ui.label(theme::text(&title, 13.5, W::Semibold).color(p.text));
                    ui.label(theme::text(&detail, 12.5, W::Regular).color(p.text2));
                });
                if can_stop {
                    stop = Btn::normal("停止即时回放并编辑").small().show(ui).clicked();
                }
            });
        });
        if stop {
            self.stop_clipping();
        }
        ui.add_space(8.0);
    }

    /// "Locked while clipping" (or recording, or streaming), while a
    /// setting fixed at capture start can't change.
    fn locked_while(&self) -> Option<String> {
        (!self.rec_state.idle()).then(|| format!("{}进行中，画面与编码设置暂时已锁定", self.rec_state.words_zh()))
    }

    /// Why a setting fixed at capture start is locked now, if it is.
    fn lock(&self) -> Option<String> {
        (!self.rec_state.idle()).then(|| format!("请先停止{}再修改此项", self.rec_state.words_zh()))
    }

    /// Frame blending's lock: none where it changes while capturing (it's
    /// taken up at the next frame), else as the rest of Video's.
    fn blend_lock(&self) -> Option<String> {
        if capture::BLEND_WHILE_CAPTURING { None } else { self.lock() }
    }

    fn clipping_group(&mut self, ui: &mut egui::Ui, f: &Filter) {
        let bytes = self.estimated_bytes(self.settings.replay_seconds as f64);
        let heavy = capture::total_memory().is_some_and(|t| bytes > t as f64 / 4.0);
        let note = format!("保存回放会保留最近 {}。大约占用 {} 内存。", length_words(self.settings.replay_seconds), human_bytes(bytes));
        let note = if heavy { format!("{note} 已超过本机内存的 1/4，游戏可能会变卡。") } else { note };
        ui_kit::list(ui, "clipping", |l| {
            if f.shows(&["clip length", "replay buffer duration", "memory"]) {
                l.row(Row::new("回放时长").tip("回放时长", "按下保存回放时向前回溯的时间长度。开启即时回放期间会缓存在内存或硬盘中，时长越长、画质越高，占用空间越多。").note(note).warn(heavy), |ui| {
                    self.length_field(ui);
                });
            }
            if f.shows(&["buffer mode", "memory", "disk", "缓存模式", "内存", "硬盘"]) {
                let note = match self.settings.buffer_mode {
                    crate::settings::BufferModeCfg::Memory => "推荐：零硬盘损耗、保存极快",
                    crate::settings::BufferModeCfg::Disk => "低内存占用，使用系统临时目录缓存",
                };
                l.row(Row::new("回放缓存位置").note(note), |ui| {
                    let cur = self.settings.buffer_mode;
                    let r = ui_kit::select(ui, cur.label(), 190.0);
                    ui_kit::menu_popup(&r, false, 210.0, |ui| {
                        for m in crate::settings::BufferModeCfg::ALL {
                            if Item::new(m.label()).check(cur == m).show(ui).clicked() {
                                self.settings.buffer_mode = m;
                            }
                        }
                    });
                });
            }
            if f.shows(&["start clipping when hasteclip opens", "auto start"]) {
                l.row(Row::new("启动 HasteClip 时自动开启即时回放"), |ui| ui_kit::switch(ui, &mut self.settings.auto_start_buffer));
            }
            if f.shows(STEAM_WORDS) {
                l.row(Row::new("Steam 录制时自动暂停").tip("Steam 录制时自动暂停", STEAM_TIP).note(self.steam_note()), |ui| ui_kit::switch(ui, &mut self.settings.pause_for_steam));
            }
        });
    }

    /// Pause while Steam records' note: what Steam is recording now, or
    /// what its Game Recording is set to.
    fn steam_note(&self) -> String {
        use crate::steam_recording::Mode;
        let mode = self.steam.mode();
        if let Some(r) = self.steam.recording() {
            let game = r.game.unwrap_or_else(|| "游戏".into());
            return if self.steam_pause.paused() { format!("Steam 正在录制 {game}，已暂停即时回放") } else { format!("Steam 正在录制 {game}") };
        }
        match mode {
            None => String::new(),
            Some(Mode::NoSteam) => "未安装 Steam".into(),
            Some(Mode::Off) => "Steam 游戏录制未开启".into(),
            Some(Mode::Background) => "Steam 正在后台录制".into(),
            Some(Mode::Manual) => "Steam 将在手动启动时录制".into(),
        }
    }

    /// Video's first group: the picture's size and shape.
    fn video_group(&mut self, ui: &mut egui::Ui, f: &Filter) {
        let lock = self.lock();
        let size = self.recorded_size();
        let native = capture::frame_size(&self.video_source(), capture::VideoSize { shape: self.settings.capture_shape(), ..Default::default() });
        let screen = capture::frame_size(&self.video_source(), Default::default());
        let res_note = match (size, native) {
            // A custom size: its boxes say it.
            _ if self.settings.resolution.exact().is_some() => String::new(),
            (Some((w, h)), Some((nw, nh))) if self.settings.resolution.short_side().is_some_and(|t| t > nw.min(nh)) => format!("将以 {w}×{h} 录制：即显示器原生尺寸，不会强行放大"),
            (Some((w, h)), _) => format!("将以 {w}×{h} 录制"),
            _ => String::new(),
        };
        let mut locked_click = false;
        ui_kit::list(ui, "video", |l| {
            if f.shows(RESOLUTION_WORDS) {
                let (_, c) = l.row(Row::new("分辨率").tip("分辨率", RESOLUTION_TIP).note(res_note.clone()).locked(lock.clone()), |ui| self.resolution_field(ui));
                locked_click |= c;
            }
            if f.shows(SHAPE_WORDS) {
                let placed = self.settings.screen.placed.is_some();
                let what = if self.settings.screen_placement().crop.is_some() { "裁剪区域" } else { "屏幕" };
                let framing = (!placed).then_some(self.settings.framing);
                let apps = matches!(self.settings.capture, settings::CaptureTarget::Apps { .. });
                let own = self.settings.capture_shape();
                let video = own.or_else(|| screen.map(|(w, h)| capture::Shape { w, h, framing: capture::Framing::Fill }));
                let shaped = video.zip(self.screen_picture());
                let note = match shaped {
                    Some((shape, size)) if own.is_none() && same_shape(shape, size) => changed_shape_note(framing, apps),
                    Some((shape, size)) => framing_note(framing, shape, size, what),
                    None => String::new(),
                };
                let go = shaped.is_some_and(|(shape, size)| own.is_none() || !same_shape(shape, size)).then_some(SHAPE_GO);
                let (_, c) = l.row(Row::new("宽高比").tip("宽高比", SHAPE_TIP).note(note).go(go).locked(lock.clone()), |ui| self.shape_field(ui, screen));
                locked_click |= c;
                if ui_kit::take_row_go(l.ui.ctx(), "宽高比") {
                    self.show_screen_card();
                }
            }
            if f.shows(&["color", "exposure", "hdr", "tone", "色彩", "调色", "曝光", "过曝", "色调映射"]) {
                l.row(
                    Row::new("色彩与防过曝").note("可在「采集源」页面一边看实时预览画面，一边调整 HDR 色调映射、曝光、亮度、对比度与饱和度。"),
                    |ui| {
                        if ui_kit::Btn::ghost("打开实时预览调色").small().show(ui).clicked() {
                            self.page = crate::Page::Sources;
                            self.sources_view.color_open = true;
                        }
                    },
                );
            }
        });
        self.say_locked(locked_click, lock);
    }

    /// The video's size and frame rate, as this page's Video pane has them:
    /// the Sources page's video dialog shows them (the size over its
    /// preview opens it).
    /// Frame blending stays here.
    pub(crate) fn video_size_rows(&mut self, ui: &mut egui::Ui) {
        let all = Filter { q: String::new() };
        self.video_group(ui, &all);
        ui_kit::gap(ui, 8.0);
        let lock = self.lock();
        let mut locked_click = false;
        ui_kit::list(ui, "scene_fps", |l| {
            let (_, c) = l.row(Row::new("帧率").locked(lock.clone()), |ui| self.fps_field(ui));
            locked_click |= c;
        });
        self.say_locked(locked_click, lock);
    }

    /// Video's motion: the frame rate, and frame blending's motion blur
    /// made from faster captures than it.
    fn motion_group(&mut self, ui: &mut egui::Ui, f: &Filter) {
        let lock = self.lock();
        let blend_lock = self.blend_lock();
        let max_blend = capture::max_blend_rate(&self.video_source());
        let blends = settings::blend_choices(self.settings.fps, max_blend);
        let samples = self.settings.blend_samples();
        let blend_note = if samples > 1 && !self.rec_state.idle() && capture::BLEND_WHILE_CAPTURING {
            format!("以 {} fps 捕获并混合为 {} fps，修改立即生效", self.settings.fps * samples, self.settings.fps)
        } else if samples > 1 {
            format!("以 {} fps 捕获并混合为 {} fps", self.settings.fps * samples, self.settings.fps)
        } else if blends.is_empty() {
            max_blend.map_or(String::new(), |hz| format!("显示器刷新率为 {hz} Hz：帧混合需要设为 {} fps 或更低", hz / 2))
        } else {
            String::new()
        };
        let fps_note = match max_blend.filter(|hz| self.settings.fps > *hz) {
            Some(hz) => format!("高于当前显示器刷新率（{hz} Hz）。高帧率更适合快动作画面，但显卡编码负载也更高。"),
            None => String::new(),
        };
        // The encoder is the main cost at high rates. Measured on this machine:
        // 1440p120 H.264 hardware used ~59% of the GPU's video engine at idle,
        // 1440p60 ~28%. Say it in the row instead of hiding it in a tooltip.
        let purpose_note = if !self.rec_state.idle() {
            // The lock banner already explains why this row can't be edited.
            ""
        } else if self.settings.fps > 60 {
            "边玩游戏边回放推荐 60 fps：更高帧率会明显增加显卡编码器负担，可能造成游戏掉帧或回放卡顿。"
        } else if self.settings.fps == 60 {
            "游戏优先档位：显卡编码占用较低，适合边玩边回放；需要更流畅的慢动作再考虑更高帧率。"
        } else {
            ""
        };
        let fps_note = match (fps_note.is_empty(), purpose_note.is_empty()) {
            (true, true) => String::new(),
            (true, false) => purpose_note.to_owned(),
            (false, true) => fps_note,
            (false, false) => format!("{fps_note} {purpose_note}"),
        };
        let mut locked_click = false;
        ui_kit::list(ui, "video_motion", |l| {
            if f.shows(FPS_WORDS) {
                let (_, c) = l.row(Row::new("帧率").note(fps_note.clone()).locked(lock.clone()), |ui| self.fps_field(ui));
                locked_click |= c;
            }
            if capture::frame_blending() && f.shows(BLEND_WORDS) {
                let (_, c) = l.row(Row::new("帧混合（动态模糊）").tip("帧混合", "以高于输出帧率的速率采样并将多帧平均融合，呈现丝滑的动态模糊效果（同时作用于回放、录像和推流）。").note(blend_note.clone()).locked(blend_lock.clone()), |ui| self.blend_field(ui, &blends));
                locked_click |= c;
                let on = samples > 1;
                l.well("blend_well", on, |l| {
                    let (_, c) = l.row(Row::new("混合方式").tip("混合方式", BLEND_TIP).kid().locked(blend_lock.clone()), |ui| {
                        if let Some(s) = blend_shape_field(ui, self.settings.blend_shape) {
                            self.settings.blend_shape = s;
                        }
                    });
                    locked_click |= c;
                });
            }
            if f.shows(&["performance", "encode", "120hz", "amd", "性能", "编码", "防丢帧", "高性能"]) {
                let (_, c) = l.row(
                    Row::new("编码性能模式")
                        .tip(
                            "编码性能模式",
                            "「高性能防丢帧」会扩大 GPU 帧缓冲队列并优先编码速度，同时保留低延迟编码，帮助减少 120Hz+ 或 AMD 显卡的录屏丢帧并降低视频引擎占用（下次开始录制/回放生效）。",
                        )
                        .locked(lock.clone()),
                    |ui| {
                        let prev = self.settings.encode_perf;
                        egui::ComboBox::from_id_salt("encode_perf_mode")
                            .width(240.0)
                            .selected_text(self.settings.encode_perf.label())
                            .show_ui(ui, |ui| {
                                for m in settings::EncodePerfCfg::ALL {
                                    ui.selectable_value(&mut self.settings.encode_perf, m, m.label());
                                }
                            });
                        if self.settings.encode_perf != prev {
                            capture::set_encode_perf(self.settings.encode_perf.into());
                        }
                    },
                );
                locked_click |= c;
            }
        });
        self.say_locked(locked_click, lock);
    }

    /// Video's file: codec, how much detail it keeps (and so how big it is), what
    /// encodes it, and its format.
    fn file_group(&mut self, ui: &mut egui::Ui, f: &Filter) {
        let lock = self.lock();
        // Found out at start, off this thread: until then, the choice as it is.
        let av1 = capture::av1_support_now();
        let hevc = capture::hevc_support_now();
        let mut locked_click = false;
        ui_kit::list(ui, "video_file", |l| {
            // macOS records HEVC through VideoToolbox but has no AV1 encoder:
            // AV1 clips from other computers still play and export.
            if (capture::AV1_RECORDING || capture::HEVC_RECORDING) && f.shows(CODEC_WORDS) {
                let (note, warn) = codec_note(self.settings.codec, self.settings.encoder, av1, hevc);
                let row = Row::new("视频编码")
                    .tip(
                        "视频编码",
                        "H.264 兼容性最好，几乎所有软件和网页都能播放。HEVC（H.265）比 H.264 更省空间，但部分网站和旧设备仍需额外的 HEVC 解码支持；AV1 在较新显卡（RTX 40系、RX 7000系、Intel Arc）上能以更小体积保留相同画质。直播推流固定使用 H.264。",
                    )
                    .note(note)
                    .warn(warn)
                    .locked(lock.clone());
                let (_, c) = l.row(row, |ui| {
                    // Only codecs this machine can record, plus the one set
                    // (settings brought from another computer), are shown:
                    // never a control that silently does nothing. H.264 can
                    // always be picked back; the note says why a fallback is
                    // in use.
                    let mut opts = vec![Seg::from("H.264")];
                    let mut codes = vec![settings::VideoCodec::H264];
                    if (capture::HEVC_RECORDING && hevc.is_some_and(|h| h.any())) || self.settings.codec == settings::VideoCodec::Hevc {
                        opts.push(Seg::from("HEVC"));
                        codes.push(settings::VideoCodec::Hevc);
                    }
                    if (capture::AV1_RECORDING && av1.is_some_and(|a| a.any())) || self.settings.codec == settings::VideoCodec::Av1 {
                        opts.push(Seg::from("AV1"));
                        codes.push(settings::VideoCodec::Av1);
                    }
                    let chosen = codes.iter().position(|c| *c == self.settings.codec).unwrap_or(0);
                    if let Some(i) = ui_kit::segmented_opts(ui, "video_codec", &opts, chosen, None, ui.is_enabled()) {
                        let next = codes[i];
                        if next != self.settings.codec {
                            self.settings.codec = next;
                            // A chosen quality level is a preference: recalculate its
                            // Mbps for the newly selected codec. Custom stays exact.
                            self.reconcile_video_quality();
                        }
                    }
                });
                locked_click |= c;
            }
            if f.shows(QUALITY_WORDS) {
                let per_min = human_bytes(self.estimated_bytes(60.0));
                let rec = self.recommended_mbps();
                let preset = self.settings.video_quality_preset.and_then(settings::QualityPreset::index);
                let quality_note = format!("{}每分钟约 {per_min}", if preset.is_some() { "" } else { "自定义码率，" });
                let (_, c) = l.row(Row::new("画质 / 码率").tip("画质 / 码率", "每秒分配的数据量。选择「较小 / 均衡 / 高画质」后会记住这一档，并在修改分辨率、帧率或编码时自动重算码率；只有直接输入具体数值才作为自定义码率保持不变。").note(quality_note).locked(lock.clone()), |ui| self.quality_field(ui, rec));
                locked_click |= c;
            }
            if f.shows(ENCODER_WORDS) {
                let (_, c) = l.row(Row::new("编码器").tip("编码器", "硬件编码几乎不占用游戏性能；软件编码较慢且会占用 CPU。").locked(lock.clone()), |ui| {
                    let r = ui_kit::select(ui, self.settings.encoder.label(), 150.0);
                    ui_kit::menu_popup(&r, false, 260.0, |ui| {
                        for e in [Encoder::Auto, Encoder::Hardware, Encoder::Software] {
                            if Item::new(e.label()).check(self.settings.encoder == e).show(ui).clicked() {
                                self.settings.encoder = e;
                            }
                        }
                    });
                });
                locked_click |= c;
            }
            if f.shows(FORMAT_WORDS) {
                // MP4 while recordings are AV1 (ffmpeg writes no AV1 into
                // MOV); the format chosen is kept for H.264.
                let av1_locked = self.recording_codec() == settings::VideoCodec::Av1;
                let mut row = Row::new("文件格式").tip("文件格式", "MP4 通用性最好；MOV 适用于 QuickTime 和 Final Cut。").locked(lock.clone());
                if av1_locked {
                    row = row.note("AV1 录制固定保存为 MP4");
                }
                let (_, c) = l.row(row, |ui| {
                    let chosen = if av1_locked { 0 } else { usize::from(self.settings.container == Container::Mov) };
                    if let Some(i) = ui_kit::segmented_opts(ui, "container", &[Seg::from("MP4"), Seg::from("MOV")], chosen, None, ui.is_enabled() && !av1_locked) {
                        self.settings.container = if i == 0 { Container::Mp4 } else { Container::Mov };
                    }
                });
                locked_click |= c;
            }
        });
        self.say_locked(locked_click, lock);
    }

    /// How the screen's captured (Windows). Game capture is the Screen
    /// source's own (its settings, on the Sources page).
    fn capture_group(&mut self, ui: &mut egui::Ui, f: &Filter) {
        let lock = self.lock();
        let mut locked_click = false;
        ui_kit::list(ui, "video_capture", |l| {
            if SCREEN_CAPTURE && f.shows(SCREEN_CAPTURE_WORDS) {
                let apps = matches!(self.settings.capture, settings::CaptureTarget::Apps { .. });
                let (note, warn) = screen_capture_note(self.settings.screen_capture, apps, capture::screen_capture_in_use(), capture::screen_capture_auto_duplicates());
                let (_, c) = l.row(Row::new("屏幕捕获方式").tip("屏幕捕获方式", SCREEN_CAPTURE_TIP).note(note).warn(warn).locked(lock.clone()), |ui| {
                    let r = ui_kit::select(ui, self.settings.screen_capture.label(), 150.0);
                    ui_kit::menu_popup(&r, false, 260.0, |ui| {
                        for m in settings::ScreenCapture::ALL {
                            if Item::new(m.label()).check(self.settings.screen_capture == m).show(ui).clicked() {
                                self.settings.screen_capture = m;
                            }
                        }
                    });
                });
                locked_click |= c;
            }
        });
        self.say_locked(locked_click, lock);
    }

    /// Where Go live streams to: each place with its stream key (dots
    /// unless shown), on or off, and what it's sent (its own size, frame
    /// rate and bitrate: Twitch takes less than YouTube), then adding one.
    /// Locked while live: what the stream was started with stays.
    fn streaming_group(&mut self, ui: &mut egui::Ui, f: &Filter) {
        let live = self.rec_state.streaming;
        let lock = live.then(|| "End the stream to change this".to_owned());
        let status = if live { self.stream_status.get() } else { Vec::new() };
        let recorded = self.recorded_size();
        let rec_fps = self.settings.fps;
        let rates = capture::stream::stream_rates(rec_fps);
        let looks = self.settings.blend_samples();
        let mut remove = None;
        let mut add = None;
        let mut locked_click = false;
        // Two of a service are told apart: "Twitch", "Twitch 2".
        let names: Vec<String> = {
            let ds = &self.settings.stream.destinations;
            ds.iter()
                .enumerate()
                .map(|(i, d)| {
                    let n = ds[..i].iter().filter(|e| e.name() == d.name()).count();
                    if n == 0 { d.name() } else { format!("{} {}", d.name(), n + 1) }
                })
                .collect()
        };
        // Going live takes all of the bitrate, for each place at once.
        let upload: u32 = self.settings.stream.ready().map(|d| d.kbps + 192).sum();
        let places = self.settings.stream.ready().count();
        // The stream's destinations, in order: the ready ones went.
        let mut sent = status.iter();
        ui_kit::list(ui, "streaming", |l| {
            if !f.shows(STREAM_WORDS) {
                return;
            }
            if self.settings.stream.destinations.is_empty() {
                l.row(Row::new("尚未添加推流目标").note("可添加 Twitch、YouTube、Kick 或自定义 RTMP 服务器及推流码，开播时会同时推送。"), |_| {});
            }
            for (i, d) in self.settings.stream.destinations.iter_mut().enumerate() {
                let went = (live && d.enabled && d.missing().is_none()).then(|| sent.next()).flatten();
                let note = match (went, d.missing()) {
                    (Some(s), _) => crate::shell::link_words(s),
                    (None, Some(what)) => format!("请填写{what}（可在 {} 后台获取）", d.service.key_from()),
                    (None, None) if d.enabled => "开播时将自动推流至此".to_owned(),
                    (None, None) => "已关闭：开播时不会推流至此".to_owned(),
                };
                let warn = went.is_some_and(|s| matches!(s.link, capture::stream::Link::Waiting { .. }));
                let (_, c) = l.row(Row::new(&names[i]).note(note).warn(warn).locked(lock.clone()), |ui| {
                    if Btn::icon(Kind::Ghost, icon::TRASH).small().tip("移除").show(ui).clicked() {
                        remove = Some(i);
                    }
                    ui_kit::switch(ui, &mut d.enabled);
                    let shown_id = egui::Id::new(("stream_key_shown", i));
                    let shown = ui.data(|m| m.get_temp::<bool>(shown_id)).unwrap_or(false);
                    if Btn::icon(Kind::Ghost, if shown { icon::EYE_SLASH } else { icon::EYE }).small().tip(if shown { "隐藏密钥" } else { "显示密钥" }).show(ui).clicked() {
                        ui.data_mut(|m| m.insert_temp(shown_id, !shown));
                    }
                    let width = (ui.available_width() - 8.0).clamp(120.0, 220.0);
                    ui_kit::secret_field(ui, egui::Id::new(("stream_key", i)), &mut d.key, "推流码", shown, width);
                });
                locked_click |= c;
                // Where it goes (Kick's and another server's own), and what
                // it's sent: under it while it's on.
                l.well(("stream_well", i), d.enabled, |l| {
                    if d.service.server().is_none() {
                        let hint = if d.service == StreamService::Kick { "rtmps://….live-video.net/app" } else { "rtmp://服务器地址/app" };
                        let (_, c) = l.row(Row::new("服务器").kid().locked(lock.clone()), |ui| {
                            let width = (ui.available_width() - 8.0).clamp(160.0, 300.0);
                            ui.allocate_ui(vec2(width, ui_kit::CONTROL_H), |ui| ui_kit::text_field(ui, &mut d.server, hint));
                        });
                        locked_click |= c;
                    }
                    let size = recorded.map(|(w, h)| capture::output_size(w, h, d.quality().short_side));
                    let res_note = size.map_or(String::new(), |(w, h)| format!("推流分辨率 {w}×{h}"));
                    let (_, c) = l.row(Row::new("分辨率").kid().note(res_note).locked(lock.clone()), |ui| stream_resolution_field(ui, i, d, recorded));
                    locked_click |= c;
                    let fps = capture::stream::stream_rate(rec_fps, d.fps);
                    let (_, c) = l.row(Row::new("帧率").tip("推流帧率", STREAM_FPS_TIP).kid().note(stream_fps_note(rec_fps, fps, looks)).locked(lock.clone()), |ui| stream_fps_field(ui, i, d, &rates, rec_fps));
                    locked_click |= c;
                    let (note, over) = stream_bitrate_note(d);
                    let (_, c) = l.row(Row::new("码率").tip("推流码率", STREAM_BITRATE_TIP).kid().note(note).warn(over).locked(lock.clone()), |ui| stream_bitrate_field(ui, i, d));
                    locked_click |= c;
                });
            }
            let note = (places > 1).then(|| format!("同时推流共需约 {} Mbps 上行带宽", mbps_words(f64::from(upload) / 1000.0)));
            let (_, c) = l.row(Row::new("添加推流平台").note(note.unwrap_or_default()).locked(lock.clone()), |ui| {
                let r = Btn::normal("添加").with_icon(icon::PLUS).trail(icon::CARET_DOWN).small().id("add_stream_destination").show(ui);
                ui_kit::menu_popup(&r, false, 200.0, |ui| {
                    for s in StreamService::ALL {
                        if Item::new(s.label()).show(ui).clicked() {
                            add = Some(s);
                        }
                    }
                });
            });
            locked_click |= c;
        });
        if let Some(i) = remove {
            let gone = self.settings.stream.destinations.remove(i);
            self.toast_icon(icon::TRASH, format!("Removed {}", gone.name()));
        }
        if let Some(s) = add {
            self.settings.stream.destinations.push(StreamDestination::new(s));
        }
        self.say_locked(locked_click, lock);
    }

    /// A locked row's control was clicked: why it's locked, in a toast.
    pub(crate) fn say_locked(&mut self, clicked: bool, why: Option<String>) {
        if clicked && let Some(why) = why {
            self.toast_icon(icon::LOCK_SIMPLE, why);
        }
    }

    fn clips_group(&mut self, ui: &mut egui::Ui, f: &Filter) {
        let p = theme::pal(ui);
        let t = &self.settings.game_titles;
        let example = if t.cs2 { "3 kills on Mirage".to_owned() } else if t.osu { crate::osu_plays::example(t) } else if t.league { "Pentakill as Jinx".to_owned() } else { "Rampage as Juggernaut".to_owned() };
        ui_kit::list(ui, "clips", |l| {
            if f.shows(&["clips folder", "location", "directory", "output"]) {
                let path = self.settings.output_dir.display().to_string();
                let home = dirs::home_dir().map(|h| h.display().to_string()).unwrap_or_default();
                let short = if !home.is_empty() && path.starts_with(&home) { format!("~{}", &path[home.len()..]) } else { path.clone() };
                l.row(Row::new("片段保存目录"), |ui| {
                    if Btn::icon(Kind::Ghost, icon::FOLDER_OPEN).small().tip(reveal_label()).show(ui).clicked() {
                        let _ = std::fs::create_dir_all(&self.settings.output_dir);
                        let _ = crate::clips::open_in_default_app(&self.settings.output_dir);
                    }
                    if Btn::normal("更改").small().show(ui).clicked()
                        && let Some(dir) = rfd::FileDialog::new().set_directory(&self.settings.output_dir).pick_folder()
                    {
                        self.settings.output_dir = dir;
                        self.refresh_clips();
                    }
                    let room = (ui.available_width() - 8.0).clamp(60.0, 240.0);
                    // Laid out here: a label would lay a job out again with
                    // its own wrapping, and show all of a long path.
                    let shown = ui.painter().layout_job(ui_kit::single_line_job(&short, theme::font(13.0, W::Regular), p.text2, room));
                    ui.label(shown).on_hover_text(&path);
                });
            }
            if f.shows(&["storage limit", "size limit", "library size", "capacity", "retention", "auto delete", "cleanup", "total size", "容量", "总大小", "上限", "循环删除", "自动删除", "自动清理"]) {
                let used = crate::retention::used_bytes(&self.clips);
                let (mut note, mut warn) = match self.settings.library_limit_gb {
                    Some(gb) => {
                        let limit = crate::retention::limit_bytes(gb);
                        if used > limit {
                            (format!("当前占用 {}，已超过上限 {}；正在从最旧片段开始永久清理。", human_bytes(used as f64), human_bytes(limit as f64)), true)
                        } else {
                            (format!("当前占用 {} / 上限 {}；超限会永久清理最旧片段，至少保留最新一个。", human_bytes(used as f64), human_bytes(limit as f64)), false)
                        }
                    }
                    None => (format!("当前占用 {}；开启后超限会永久清理最旧片段（不含截图与仅云端片段）。", human_bytes(used as f64)), false),
                };
                if self.settings.library_limit_gb.is_some()
                    && let Some(problem) = &self.retention_problem
                {
                    note = format!("{note} {problem}");
                    warn = true;
                }
                let tip = "开启后，当本机视频片段与剪辑保留素材的总大小超过上限时，会从最旧的片段开始循环清理，直到回到上限以内；更改片段保存目录后，对新目录同样生效。至少保留最新的一个视频片段；正在播放、编辑、渲染、分享上传或云端读写的片段会跳过并在之后重试。自动清理会永久删除本机文件，不经过回收站且无法撤销；已与云端确认保存的最新版本会保留云端副本。不计入截图和仅存云端的片段。";
                l.row(Row::new("总容量上限").tip("总容量上限与循环清理", tip).note(note).warn(warn), |ui| {
                    let mut on = self.settings.library_limit_gb.is_some();
                    if ui_kit::switch(ui, &mut on).changed() {
                        self.settings.library_limit_gb = if on { Some(crate::retention::DEFAULT_LIMIT_GB) } else { None };
                        if !on {
                            self.retention_problem = None;
                        }
                    }
                    if let Some(gb) = self.settings.library_limit_gb {
                        let field = ValueField {
                            id: egui::Id::new("vf_library_limit_gb"),
                            value: f64::from(gb),
                            decimals: 0,
                            range: 1.0..=f64::from(crate::retention::MAX_LIMIT_GB),
                            unit: "GB",
                            width: 104.0,
                            hint: "支持 1 到 100000 GB 任意容量",
                            presets: [20u32, 50, 100, 200, 500, 1000].into_iter().map(|n| Preset::new(format!("{n} GB"), f64::from(n))).collect(),
                        };
                        if let Some(v) = field.show(ui) {
                            self.settings.library_limit_gb = Some(v.round().clamp(1.0, f64::from(crate::retention::MAX_LIMIT_GB)) as u32);
                        }
                    }
                });
            }
            if f.shows(&["import", "other apps", "nvidia", "shadowplay", "medal", "discord", "obs", "steam", "outplayed", "amd"]) {
                l.row(Row::new("导入外部片段").note(crate::import_apps::FROM), |ui| {
                    if Btn::normal("导入…").small().id("settings_import").show(ui).clicked() {
                        self.open_import();
                    }
                });
            }
            if f.shows(&["folder per game"]) {
                l.row(Row::new("按游戏分文件夹保存").tip("按游戏分文件夹保存", "按游戏名称自动创建子文件夹存放片段，非游戏桌面片段保存在 Desktop。"), |ui| ui_kit::switch(ui, &mut self.settings.folder_per_game));
            }
            if f.shows(&["name clips after what happened", "game events", "osu", "names", "titles", "tosu"]) {
                let note = if self.settings.game_details { format!("例如：“{example}”") } else { "片段将按保存时间命名".to_owned() };
                l.row(Row::new("根据游戏事件自动命名").tip("根据游戏事件自动命名", "自动将精彩操作写入文件名，例如“3 kills on Mirage”。未检测到事件时保留时间戳命名。").note(note), |ui| {
                    ui_kit::switch(ui, &mut self.settings.game_details);
                    let shown = theme::toggle(ui.ctx(), egui::Id::new("names_customize"), self.settings.game_details, theme::NORMAL);
                    if shown > 0.0 {
                        ui.multiply_opacity(shown);
                        if Btn::normal("自定义").trail(icon::CARET_RIGHT).small().show(ui).clicked() && self.settings.game_details {
                            self.naming_open = true;
                        }
                    }
                });
            }
            if f.shows(&["delete", "trash", "recycle", "permanently"]) {
                let bin = crate::store::bin_name();
                l.row(Row::new("删除片段时"), |ui| {
                    let opts = [Seg::from(&*format!("移至{bin}").leak()), Seg::from("永久删除")];
                    if let Some(i) = ui_kit::segmented_opts(ui, "delete_mode", &opts, usize::from(self.settings.delete_permanently), None, true) {
                        self.settings.delete_permanently = i == 1;
                    }
                });
            }
        });
    }

    fn screenshots_group(&mut self, ui: &mut egui::Ui, f: &Filter) {
        use crate::settings::ScreenshotFormat;
        ui_kit::list(ui, "screenshots", |l| {
            // The key is set under Shortcuts, with the others; it's off
            // until chosen, so it's shown here too, a click from choosing it.
            if f.shows(&["screenshots", "shortcut", "hotkey", "keyboard"]) {
                let action = ShortcutAction::Screenshot;
                let keys = self.shortcut_keys(action);
                // Off says itself (its button reads Choose a key).
                let note = if keys.is_none() { "" } else { "在快捷键页中设置" };
                l.row(Row::new("快捷键").note(note), |ui| {
                    if Btn::normal(if keys.is_none() { "设置按键" } else { "更改" }).small().show(ui).clicked() {
                        self.recording_shortcut = Some((action, None));
                        self.open_settings(Pane::Shortcuts);
                    }
                    if let Some(k) = &keys {
                        ui_kit::keycaps(ui, k, false);
                    }
                });
            }
            if f.shows(&["screenshots", "format", "png", "jpg", "jpeg"]) {
                let jpg = self.settings.screenshot_format == ScreenshotFormat::Jpg;
                let note = if jpg { "体积约为 PNG 的 1/4，适合分享" } else { "无损保留每个像素" };
                let tip = "截图会保存在对应游戏的片段目录中。PNG 无损保留每个像素；JPG 体积只有约四分之一，且保留完整色彩，文字依然锐利。";
                l.row(Row::new("截图格式").tip("截图格式", tip).note(note), |ui| {
                    let opts = [Seg::from("PNG"), Seg::from("JPG")];
                    if let Some(i) = ui_kit::segmented_opts(ui, "screenshot_format", &opts, usize::from(jpg), None, true) {
                        self.settings.screenshot_format = if i == 1 { ScreenshotFormat::Jpg } else { ScreenshotFormat::Png };
                    }
                });
            }
            if f.shows(&["screenshots", "copy", "clipboard", "paste"]) {
                l.row(Row::new("同时复制到剪贴板").tip("同时复制到剪贴板", "截图时自动复制到剪贴板，方便直接粘贴发送。").note("可直接粘贴到聊天软件"), |ui| ui_kit::switch(ui, &mut self.settings.copy_screenshots));
            }
        });
    }

    fn sound_group(&mut self, ui: &mut egui::Ui, f: &Filter) {
        let mut add = false;
        ui_kit::list(ui, "sound", |l| {
            l.row(Row::new("保存片段时播放提示音"), |ui| ui_kit::switch(ui, &mut self.settings.save_sound.enabled));
            let on = self.settings.save_sound.enabled;
            l.well("save_sound_well", on, |l| {
                let cfg = &mut self.settings.save_sound;
                l.row(Row::new("提示音效").kid(), |ui| {
                    let name = crate::sound::BUILTIN
                        .iter()
                        .find(|(id, _)| *id == cfg.sound)
                        .map(|(_, n)| (*n).to_owned())
                        .or_else(|| cfg.custom.iter().find(|c| crate::sound::id_of(c) == cfg.sound).map(|c| c.name.clone()))
                        .unwrap_or_else(|| "尚未添加提示音".to_owned());
                    let r = ui_kit::select(ui, &name, 150.0);
                    let mut remove = None;
                    ui_kit::menu_popup(&r, false, 240.0, |ui| {
                        for (id, n) in crate::sound::BUILTIN {
                            if Item::new(n).check(cfg.sound == id).show(ui).clicked() {
                                cfg.sound = id.to_owned();
                                crate::sound::preload(id);
                                crate::sound::play(id, cfg.volume, cfg.recorded);
                            }
                        }
                        if !cfg.custom.is_empty() {
                            ui_kit::menu_sep(ui);
                        }
                        for (i, c) in cfg.custom.iter().enumerate() {
                            let id = crate::sound::id_of(c);
                            ui_kit::submenu(ui, Item::new(c.name.clone()).check(cfg.sound == id), |ui| {
                                if Item::new("使用此音效").icon(icon::CHECK).show(ui).clicked() {
                                    cfg.sound = id.clone();
                                    crate::sound::play(&id, cfg.volume, cfg.recorded);
                                }
                                if Item::new("移除").icon(icon::TRASH).danger().show(ui).clicked() {
                                    remove = Some(i);
                                }
                            });
                        }
                        ui_kit::menu_sep(ui);
                        if Item::new("添加自定义音效…").icon(icon::PLUS).tip("支持 MP3、WAV、OGG、FLAC 等音频文件").show(ui).clicked() {
                            add = true;
                        }
                    });
                    if let Some(i) = remove {
                        let gone = cfg.custom.remove(i);
                        if cfg.sound == crate::sound::id_of(&gone) {
                            cfg.sound = crate::settings::SaveSound::default().sound;
                        }
                        crate::sound::remove_custom(&gone);
                    }
                    let ready = crate::sound::BUILTIN.iter().any(|(id, _)| *id == cfg.sound)
                        || cfg.custom.iter().any(|c| crate::sound::id_of(c) == cfg.sound);
                    if Btn::normal("试听").with_icon(egui_phosphor::fill::PLAY).small().enabled(ready).tip("播放当前提示音；不会保存到片段").show(ui).clicked() {
                        crate::sound::play(&cfg.sound, cfg.volume, cfg.recorded);
                    }
                    if Btn::normal("加载提示音…").with_icon(icon::PLUS).small().tip("加载 MP3、WAV、OGG、FLAC 等自定义提示音").show(ui).clicked() {
                        add = true;
                    }
                });
                l.row(Row::new("音量").kid(), |ui| {
                    let p = theme::pal(ui);
                    ui.label(theme::text(format!("{:.0}%", cfg.volume * 100.0), 13.0, W::Regular).color(p.text2));
                    let r = crate::transport::slider(ui, &mut cfg.volume, 150.0).on_hover_text("松开试听音量");
                    if r.drag_stopped() || (r.changed() && !r.dragged()) {
                        crate::sound::play(&cfg.sound, cfg.volume, cfg.recorded);
                    }
                });
                l.row(Row::new("同时录进片段音轨").kid().tip("同时录进片段音轨", "保存瞬间的提示音也会被写入之后录制的视频片段中。"), |ui| ui_kit::switch(ui, &mut cfg.recorded));
            });
        });
        let _ = f;
        if add {
            let picked = rfd::FileDialog::new().add_filter("Audio", &["mp3", "wav", "ogg", "oga", "opus", "flac", "m4a", "aac", "wma"]).pick_file();
            if let Some(path) = picked {
                let cfg = &mut self.settings.save_sound;
                match crate::sound::add_custom(&path, &cfg.custom) {
                    Ok(c) => {
                        cfg.sound = crate::sound::id_of(&c);
                        cfg.enabled = true;
                        crate::sound::play(&cfg.sound, cfg.volume, cfg.recorded);
                        cfg.custom.push(c);
                    }
                    Err(e) => self.toast_error(e),
                }
            }
        }
    }

    fn shortcuts_group(&mut self, ui: &mut egui::Ui, f: &Filter) {
        let p = theme::pal(ui);
        if let Err(e) = &self.hotkeys {
            ui.label(theme::text(format!("Shortcuts are unavailable: {e}"), 12.5, W::Regular).color(p.warn));
            ui.add_space(6.0);
        }
        // The desktop keeps the keys (Wayland, but KDE Plasma, where they're
        // set from here): it may ask to confirm them, and has the last word.
        let desktop = self.hotkeys.as_ref().is_ok_and(|h| h.via_desktop() && !h.keys_set_here());
        let mut add = false;
        ui_kit::list(ui, "shortcuts", |l| {
            let actions: Vec<ShortcutAction> = self.settings.shortcuts.actions().into_iter().filter(|a| a.available()).collect();
            let clips = actions.iter().filter(|a| a.saves_clip()).count();
            for (n, action) in actions.into_iter().enumerate() {
                // Save clip's shortcuts, then a way to add another.
                if n == clips && self.settings.shortcuts.more_clips.len() < settings::MAX_MORE_CLIPS && f.shows(&["save clip", "shortcut", "hotkey", "keyboard", "length", "add"]) {
                    l.row(Row::new("添加回放保存快捷键").note("可为同一回放缓存设置不同回溯时长"), |ui| {
                        add = Btn::normal("添加").with_icon(icon::PLUS).small().id("add_clip_shortcut").show(ui).clicked();
                    });
                }
                let label = match action {
                    ShortcutAction::MoreClip(i) => format!("保存回放片段 {}", u32::from(i) + 2),
                    a => a.label().to_owned(),
                };
                if !f.shows(&[label.as_str(), "shortcut", "hotkey", "keyboard"]) {
                    continue;
                }
                let off = self.settings.shortcuts.get(action).is_empty();
                let note = match action {
                    ShortcutAction::SaveClip if desktop => "全局生效（录制时按下会添加标记点）。",
                    ShortcutAction::SaveClip => "全局生效，游戏中同样可用（录制时按下会添加标记点）。",
                    // Off says itself: its keys read Off.
                    ShortcutAction::Screenshot if off => "",
                    ShortcutAction::Screenshot => "全局生效，游戏中同样可用",
                    _ => "",
                };
                let problem = self.shortcut_problem(action);
                // A length clipping doesn't keep: what it saves till it does.
                let short = self.clip_shortfall(action);
                let note = problem.clone().or(short).unwrap_or_else(|| note.to_owned());
                l.row(Row::new(&label).note(note).warn(problem.is_some()), |ui| self.shortcut_editor(ui, action));
            }
            // On Wayland the desktop keeps the keys (the user's, once set):
            // they're changed in its own editor.
            if desktop && self.hotkeys.as_ref().is_ok_and(|h| h.desktop_configurable()) && f.shows(&["shortcut", "hotkey", "keyboard", "system settings"]) {
                let mut open = false;
                l.row(Row::new("Keys").note("Your desktop decides these shortcuts' keys. Set or change them in its window, opened from here."), |ui| {
                    open = Btn::normal("Set up keys").small().show(ui).clicked();
                });
                if open && let Ok(h) = &self.hotkeys {
                    h.configure_desktop();
                }
            }
        });
        if add {
            // Its length: the first common one no other Save clip shortcut has.
            let s = &self.settings.shortcuts;
            let taken: Vec<Option<u32>> = s.actions().into_iter().filter(|a| a.saves_clip()).map(|a| s.clip_secs(a)).collect();
            let secs = CLIP_LENGTHS.into_iter().find(|l| !taken.contains(&Some(*l))).unwrap_or(30);
            self.settings.shortcuts.more_clips.push(settings::ClipShortcut { keys: String::new(), secs: Some(secs) });
            // Its keys next: listening for them.
            let i = self.settings.shortcuts.more_clips.len() - 1;
            self.recording_shortcut = Some((ShortcutAction::MoreClip(i as u8), None));
        }
    }

    /// What a Save clip shortcut saves while its length is more than
    /// clipping keeps: all it keeps (it never does nothing).
    fn clip_shortfall(&self, action: ShortcutAction) -> Option<String> {
        let secs = self.settings.shortcuts.clip_secs(action)?;
        let kept = self.settings.replay_seconds;
        (secs > kept).then(|| format!("在总回放时长调长前仅保存 {}", length_words(kept)))
    }

    /// How far back a Save clip shortcut reaches: Clip length (all that's
    /// kept), one of the common lengths, or one of your own (Custom, in
    /// seconds), as Settings' Resolution offers a height of your own.
    fn clip_length_field(&mut self, ui: &mut egui::Ui, action: ShortcutAction) {
        let secs = self.settings.shortcuts.clip_secs(action);
        let kept = self.settings.replay_seconds;
        let mut choices = vec![Choice::new("全部回放时长").note(length_words(kept))];
        choices.extend(CLIP_LENGTHS.iter().map(|&s| Choice::new(length_words(s)).note(if s > kept { "超过当前缓存时长" } else { "" })));
        let now = match secs {
            None => Some(0),
            Some(s) => CLIP_LENGTHS.iter().position(|l| *l == s).map(|i| i + 1),
        };
        let id = format!("clip_length_{action:?}");
        let field = ChoiceField { id: &id, choices, custom: Some(ui_kit::Custom { unit: "秒", range: 5..=3600, note: "任意时长" }), width: 150.0 };
        match field.show(ui, now, secs.unwrap_or(kept)) {
            Some(Chosen::Choice(0)) => self.settings.shortcuts.set_clip_secs(action, None),
            Some(Chosen::Choice(k)) => self.settings.shortcuts.set_clip_secs(action, Some(CLIP_LENGTHS[k - 1])),
            Some(Chosen::Number(s)) => self.settings.shortcuts.set_clip_secs(action, Some(s)),
            None => {}
        }
    }

    /// macOS: what HasteClip needs macOS to allow, whether it's allowed,
    /// and a way to allow what isn't. Nothing here nags: a permission left
    /// off only shows as off when someone looks.
    #[cfg(target_os = "macos")]
    fn permissions_group(&mut self, ui: &mut egui::Ui, f: &Filter) {
        use crate::setup::Need;
        let p = theme::pal(ui);
        let mut ask = None;
        let mut all = true;
        ui_kit::list(ui, "permissions", |l| {
            for need in Need::ALL {
                let mut words = vec![need.label(), "permission", "privacy", "allow"];
                words.extend_from_slice(need.words());
                if !f.shows(&words) {
                    continue;
                }
                let allowed = need.allowed();
                all &= allowed;
                l.row(Row::new(need.label()).note(need.why()), |ui| {
                    if allowed {
                        ui.label(theme::text(format!("{}  Allowed", icon::CHECK), 13.0, W::Medium).color(p.text2));
                    } else if Btn::normal("Allow").small().show(ui).clicked() {
                        ask = Some(need);
                    }
                });
            }
        });
        if let Some(need) = ask {
            need.ask();
            if need == Need::Keys {
                self.start_key_tap();
            }
        }
        if !all {
            // Back from System Settings, it shows as allowed.
            ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
        }
    }

    fn voice_group(&mut self, ui: &mut egui::Ui, f: &Filter) {
        let problem = self.voice.problem.lock().unwrap().clone();
        let note = if self.settings.voice_clip {
            match (problem, self.voice_mic().is_none()) {
                (Some(p), _) => format!("无法监听：{p}"),
                (None, true) => "请先在采集源页面添加麦克风".to_owned(),
                _ => "说出“HasteClip that”".to_owned(),
            }
        } else {
            "说出“HasteClip that”".to_owned()
        };
        let (to_hear, all) = self.voice_review.summary();
        let mut review = false;
        ui_kit::list(ui, "voice", |l| {
            if f.shows(&["save by voice", "hasteclip that", "speech", "command", "voice"]) {
                l.row(Row::new("语音保存回放").tip("语音保存回放", "开启即时回放时说出“HasteClip that”即可保存；录制时说出则会添加标记点。语音识别完全在本地进行。").note(note), |ui| ui_kit::switch(ui, &mut self.settings.voice_clip));
            }
            if f.shows(&["voice samples", "keep", "review", "improve"]) {
                l.row(Row::new("保留语音样本").tip("保留语音样本", "每次触发或接近触发语音指令时保留约 6 秒麦克风录音，方便回听纠错（仅保存在本地）。"), |ui| ui_kit::switch(ui, &mut self.settings.voice_samples));
                let open = self.settings.voice_samples || all > 0;
                l.well("samples_well", open, |l| {
                    let label = if to_hear > 0 { format!("{to_hear} 条待听样本") } else if all > 0 { format!("共 {all} 条样本") } else { "暂无样本".to_owned() };
                    l.row(Row::new(&label).kid(), |ui| {
                        review = Btn::normal("查看").small().enabled(all > 0).show(ui).clicked();
                    });
                });
            }
        });
        if review {
            self.open_voice_review();
        }
    }

    fn app_group(&mut self, ui: &mut egui::Ui, f: &Filter) {
        ui_kit::list(ui, "app", |l| {
            if f.shows(&["appearance", "theme", "dark", "light", "system"]) {
                l.row(Row::new("外观主题"), |ui| {
                    let chosen = settings::Theme::ALL.iter().position(|t| *t == self.settings.theme).unwrap_or(0);
                    let opts = [Seg { icon: Some(icon::SUN), label: "浅色", tip: Some("明亮通透的 Quiet Glass（默认）") }, Seg { icon: Some(icon::MOON), label: "深色", tip: Some("深空蓝黑的 Quiet Glass，适合暗光和游戏环境") }];
                    if let Some(i) = ui_kit::segmented_opts(ui, "theme", &opts, chosen, None, true) {
                        self.settings.theme = settings::Theme::ALL[i];
                        ui.ctx().set_theme(self.settings.theme.preference());
                    }
                });
            }
            if f.shows(&["open at login", "autostart", "startup", "start with", "start in the tray", "start in the menu bar", "start minimized", "start minimised"]) {
                let mut on = crate::autostart::is_on();
                let (r, _) = l.row(Row::new(crate::autostart::label()), |ui| ui_kit::switch(ui, &mut on));
                if r.changed()
                    && let Err(e) = crate::autostart::set(on)
                {
                    on = !on;
                    self.toast_error(format!("Couldn't change that: {e}"));
                }
                // Where it starts. Only with a tray: without one, its window
                // opens all the same (see `main`).
                let place = if cfg!(target_os = "macos") { "菜单栏" } else { "系统托盘" };
                let label = format!("启动时最小化到{place}");
                let tip = format!("开机自启后在{place}静默运行，即时回放和快捷键正常生效，不弹出主窗口。");
                l.well("autostart_well", on && self.tray.is_some(), |l| {
                    l.row(Row::new(&label).kid().tip(&label, &tip), |ui| ui_kit::switch(ui, &mut self.settings.start_in_tray));
                });
            }
            if self.tray.is_some() && f.shows(&["closing the window", "tray", "menu bar", "quit"]) {
                let place = if cfg!(target_os = "macos") { "菜单栏" } else { "系统托盘" };
                l.row(Row::new("关闭主窗口时").tip("关闭主窗口时", "最小化到托盘后，后台即时回放和快捷键仍会继续工作。"), |ui| {
                    let keep = format!("最小化到{place}");
                    let opts = [Seg::from(&*keep.leak()), Seg::from("直接退出")];
                    if let Some(i) = ui_kit::segmented_opts(ui, "close_mode", &opts, usize::from(!self.settings.close_to_tray), None, true) {
                        self.settings.close_to_tray = i == 0;
                        self.settings.close_asked = true;
                    }
                });
            }
            if f.shows(&["discord", "activity", "rich presence"]) {
                let clipping_a_game = !self.rec_state.idle() && self.clipped_game.is_some();
                let note = match (self.settings.discord_presence, clipping_a_game) {
                    (false, _) => "",
                    (true, false) => "录制游戏时显示状态",
                    (true, true) if self.presence.connected() => "已在 Discord 显示",
                    (true, true) => "Discord 未运行",
                };
                let tip = "捕获游戏时在 Discord 个人状态显示正在使用 HasteClip 录制（需要运行 Discord）。";
                l.row(Row::new("Discord 状态联动").tip("Discord 状态联动", tip).note(note), |ui| ui_kit::switch(ui, &mut self.settings.discord_presence));
            }
            #[cfg(not(target_os = "macos"))]
            if f.shows(&["wizard", "setup", "onboarding", "向导", "首次", "配置"]) {
                l.row(Row::new("首次启动配置向导").note("重新引导设置录制项目、保存位置、回放参数与麦克风"), |ui| {
                    if Btn::normal("重新打开向导…").small().show(ui).clicked() {
                        if !self.rec_state.idle() {
                            if self.rec_state.clipping {
                                self.stop_clipping();
                            }
                            if self.rec_state.recording {
                                self.stop_recording();
                            }
                            self.toast_icon(icon::INFO, "已临时关闭即时回放以便修改配置，完成后将自动恢复");
                        }
                        self.setup_open = true;
                        self.setup_step = 0;
                    }
                });
            }
            if f.shows(&["debug", "log", "performance", "调试", "日志", "性能", "诊断"]) {
                let (r, _) = l.row(
                    Row::new("性能调试日志").note("开启后，记录 GPU 适配器、编码器耗时、分辨率与丢帧诊断；每次保存视频时会生成同名 .log 文件，也可点击右侧立即导出。"),
                    |ui| {
                        ui.horizontal(|ui| {
                            if self.settings.debug_log {
                                if Btn::ghost("清空日志").small().show(ui).clicked() {
                                    capture::diag_clear();
                                    self.toast_icon(icon::CHECK, "已清空诊断日志");
                                }
                                if Btn::normal("导出日志").small().show(ui).clicked() {
                                    let diag = capture::diag_snapshot();
                                    let out = self.clip_folder().join(format!(
                                        "hasteclip_debug_{}.log",
                                        chrono::Local::now().format("%Y%m%d_%H%M%S")
                                    ));
                                    let report = format!(
                                        "HasteClip Debug Log\nVersion: {}\nFPS: {} (blend: {})\nResolution: {:?}\nBitrate: {} Mbps\nCodec: {:?}\nEncoderMode: {:?}\nEncodePerf: {:?}\nBufferMode: {:?}\nColorGrade: {:?}\nCPU cores: {}\n\n--- Capture & GPU Diagnostics ---\n{}\n",
                                        env!("CARGO_PKG_VERSION"),
                                        self.settings.fps,
                                        self.settings.blend_fps,
                                        self.settings.resolution,
                                        self.settings.video_bitrate_mbps,
                                        self.settings.codec,
                                        self.settings.encoder,
                                        self.settings.encode_perf,
                                        self.settings.buffer_mode,
                                        self.settings.color_grade,
                                        std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0),
                                        if diag.is_empty() { "(no diagnostic lines recorded yet)".to_owned() } else { diag }
                                    );
                                    if std::fs::write(&out, report).is_ok() {
                                        self.toast_icon(icon::CHECK, format!("已导出调试日志: {}", out.display()));
                                    } else {
                                        self.toast_error("导出调试日志失败");
                                    }
                                }
                            }
                            ui_kit::switch(ui, &mut self.settings.debug_log)
                        })
                        .inner
                    },
                );
                if r.changed() {
                    capture::set_diag_enabled(self.settings.debug_log);
                }
            }
        });
    }

    /// The license and derivative-project notice, and going back to the
    /// defaults, last. Updates are automatic and have no settings here.
    fn about_group(&mut self, ui: &mut egui::Ui, f: &Filter) {
        let idle = self.rec_state.idle();
        ui_kit::list(ui, "about", |l| {
            // The copyright notice the GPL asks copies to keep showing.
            if f.shows(&["license", "licence", "about", "source code", "copyright", "open source", "开源", "协议", "版权"]) {
                l.row(
                    Row::new("开源协议与二次开发声明").note(format!(
                        "HasteClip CH Optimize V{}（非官方中文优化版）· 基于 HasteClip（© Kaillr）的二次开发，遵循 GNU GPL v3 或更高版本。原项目：{}",
                        self.updater.version(),
                        crate::update::REPO
                    )),
                    |ui| {
                        if Btn::ghost("本项目仓库").small().show(ui).clicked() {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(crate::update::PROJECT_REPO));
                        }
                        if Btn::ghost("原项目仓库").small().show(ui).clicked() {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(crate::update::REPO));
                        }
                        if Btn::ghost("发布页").small().show(ui).clicked() {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(format!("{}/releases", crate::update::PROJECT_REPO)));
                        }
                    },
                );
            }
            if f.shows(&["reset", "defaults", "重置"]) {
                l.row(Row::new("重置所有设置").note("已保存的片段、目录、场景采集源和推流密钥会保留。"), |ui| {
                    let b = Btn::new(Kind::DangerText, "重置…").small().tip("恢复默认设置").locked((!idle).then(|| "请先停止捕获".to_owned()));
                    if b.show(ui).clicked() {
                        self.confirm_reset = true;
                    }
                });
            }
        });
    }

    /// The clip length: type any length (digits fill the clock: "230" is 2:30)
    /// or pick one.
    fn length_field(&mut self, ui: &mut egui::Ui) {
        let field = ValueField {
            id: egui::Id::new("vf_length"),
            value: f64::from(self.settings.replay_seconds),
            decimals: 0,
            range: 5.0..=3600.0,
            unit: "",
            width: 116.0,
            // ↑ ↓ aren't in the text font: the icon font's arrows stand in.
            hint: &format!("Type the digits: 230 is 2:30. {} {} change the part chosen", theme::icon::ARROW_UP, theme::icon::ARROW_DOWN),
            presets: REPLAY_CHOICES.iter().map(|&s| Preset::new(length_words(s), f64::from(s))).collect(),
        };
        if let Some(v) = field.show_time(ui) {
            self.settings.replay_seconds = v.round() as u32;
        }
    }

    /// The aspect ratio recordings are made in: picked, nothing to type (the
    /// screen's, or a common one), or two numbers of your own (Custom), each
    /// in its own box.
    fn shape_field(&mut self, ui: &mut egui::Ui, screen: Option<(u32, u32)>) {
        // A custom size is its own shape: shown, not picked.
        if let Some((w, h)) = self.settings.resolution.exact() {
            ui.add_enabled_ui(false, |ui| ui_kit::select(ui, &ratio_label(w, h), 150.0)).inner.on_disabled_hover_text("Your custom size sets it. Pick a resolution in p to choose one.");
            return;
        }
        // Custom starts from the screen's own shape: nothing changes till it's typed.
        let same = screen.map_or(String::new(), |(w, h)| format!("{w}×{h}"));
        let from = screen.map_or([16, 9], |(w, h)| ui_kit::ratio_of(w as f64 / h.max(1) as f64));
        if let Some(shape) = ui_kit::ratio_field(ui, "video_shape", (SAME_AS_SCREEN, &same), self.settings.shape, from) {
            self.settings.shape = shape;
        }
    }

    /// The resolution: Native or one in p, in the aspect ratio chosen,
    /// picked from its menu; or a size of its own, its width and height in
    /// boxes beside it (the shape kept, if its link's on).
    fn resolution_field(&mut self, ui: &mut egui::Ui) {
        let r = self.settings.resolution;
        let exact = r.exact();
        // Native in the aspect ratio chosen (a custom size isn't one).
        let aspect = capture::VideoSize { shape: self.settings.aspect_shape(), ..Default::default() };
        let native = capture::frame_size(&self.video_source(), aspect);
        let shown = if exact.is_some() { "自定义".to_owned() } else { r.label() };
        let menu = ui_kit::select(ui, &shown, if exact.is_some() { 110.0 } else { 150.0 });
        let mut picked = None;
        ui_kit::menu_popup(&menu, false, 260.0, |ui| {
            for p in OutputResolution::PRESETS {
                let note = match (p, native) {
                    (OutputResolution::Native, Some((w, h))) => format!("{w}×{h}"),
                    _ => p.note().to_owned(),
                };
                if Item::new(p.label()).check(exact.is_none() && p.short_side() == r.short_side()).value(note).show(ui).clicked() {
                    picked = Some(p);
                }
            }
            ui_kit::menu_sep(ui);
            // From the size it records at now, the width chosen to type over.
            if Item::new("自定义尺寸…").check(exact.is_some()).value("任意宽高").show(ui).clicked() && exact.is_none() {
                let (w, h) = self.recorded_size().unwrap_or((1920, 1080));
                picked = Some(OutputResolution::Exact(w & !1, h & !1));
                ui_kit::type_in_size(ui.ctx(), "res_size");
            }
        });
        if let Some(p) = picked {
            self.settings.resolution = p;
        }
        if let Some(size) = self.settings.resolution.exact()
            && let Some((w, h)) = ui_kit::size_field(ui, "res_size", size, 144..=capture::MAX_SIDE, 144..=capture::MAX_SIDE)
        {
            self.settings.resolution = OutputResolution::Exact(w, h);
        }
    }

    fn fps_field(&mut self, ui: &mut egui::Ui) {
        let fps = self.settings.fps;
        let hz = capture::display_refresh(&self.video_source());
        let choices = settings::fps_choices(hz);
        let max = settings::MAX_FPS;
        let hint = format!("支持 10 到 {max} 的任意帧率");
        let field = ValueField {
            id: egui::Id::new("vf_fps"),
            value: f64::from(fps),
            decimals: 0,
            range: 10.0..=f64::from(max),
            unit: "fps",
            width: 104.0,
            hint: &hint,
            presets: choices.iter().map(|&f| Preset::new(format!("{f} fps"), f64::from(f)).note(hz.filter(|hz| f > *hz).map_or(String::new(), |hz| format!("高于 {hz} Hz")))).collect(),
        };
        if let Some(v) = field.show(ui) {
            self.settings.fps = v as u32;
        }
    }

    /// Smaller / Balanced / High, worked out from the picture's size and
    /// frame rate, and the bitrate itself to type. The chosen level is saved
    /// in `video_quality_preset`; only typing a value makes it Custom.
    pub(crate) fn quality_field(&mut self, ui: &mut egui::Ui, rec: Option<u32>) {
        let mbps = self.settings.video_bitrate_mbps;
        let presets: Vec<(&str, u32)> = rec.map_or(Vec::new(), |r| vec![("较小", round_mbps(r as f64 * 0.5)), ("均衡", r), ("高画质", round_mbps(r as f64 * 2.0))]);
        let preset = self.settings.video_quality_preset.and_then(settings::QualityPreset::index);
        let field = ValueField {
            id: egui::Id::new("vf_mbps"),
            value: f64::from(mbps),
            decimals: 0,
            range: 1.0..=300.0,
            unit: "Mbps",
            width: 104.0,
            hint: "支持 1 到 300 Mbps 任意码率",
            presets: presets.iter().map(|&(n, m)| Preset::new(n, f64::from(m)).note(format!("{m} Mbps"))).collect(),
        };
        if let Some(v) = field.show(ui) {
            let mbps = v as u32;
            self.settings.video_bitrate_mbps = mbps;
            self.settings.video_quality_preset = Some(rec.and_then(|r| preset_index(mbps, r)).map_or(settings::QualityPreset::Custom, settings::QualityPreset::from_index));
        }
        if !presets.is_empty() {
            let opts: Vec<Seg> = presets.iter().map(|(n, _)| Seg { icon: None, label: n, tip: None }).collect();
            if let Some(i) = ui_kit::segmented_opts(ui, "quality_preset", &opts, preset.unwrap_or(usize::MAX), None, ui.is_enabled()) {
                self.settings.video_bitrate_mbps = presets[i].1;
                self.settings.video_quality_preset = Some(settings::QualityPreset::from_index(i));
            }
        }
    }

    /// Frame blending: Off, or one of the rates it can capture at, picked.
    /// They're whole multiples of the frame rate, so there's nothing of your
    /// own to type.
    fn blend_field(&mut self, ui: &mut egui::Ui, choices: &[u32]) {
        let fps = self.settings.fps;
        let samples = self.settings.blend_samples();
        // After the frame rate changed: the nearest multiple of it.
        if samples > 1 {
            self.settings.blend_fps = fps * samples;
        }
        let used = choices.iter().copied().filter(|&r| r <= fps * samples).max().filter(|_| samples > 1);
        let mut list = vec![Choice::new("关闭")];
        list.extend(choices.iter().map(|r| Choice::new(format!("自 {r} fps 混合"))));
        let now = used.and_then(|r| choices.iter().position(|c| *c == r)).map_or(0, |i| i + 1);
        let field = ChoiceField { id: "vf_blend", choices: list, custom: None, width: 150.0 };
        match field.show(ui, Some(now), 0) {
            Some(Chosen::Choice(0)) => self.settings.blend_fps = 0,
            Some(Chosen::Choice(i)) => self.settings.blend_fps = choices[i - 1],
            _ => {}
        }
    }

    /// What's wrong with a shortcut, if anything.
    fn shortcut_problem(&self, action: ShortcutAction) -> Option<String> {
        let listening = self.recording_shortcut.map(|(a, _)| a) == Some(action);
        match (listening, self.recording_shortcut.and_then(|(_, e)| e)) {
            (true, Some(e)) => Some(e.to_owned()),
            (false, _) => {
                if let Some(e) = self.hotkeys.as_ref().ok().and_then(|h| h.error_for(action)) {
                    return Some(format!("Not working: {e}."));
                }
                // The desktop has the last word on Wayland: say if it chose
                // differently (where it isn't told from here).
                if self.hotkeys.as_ref().is_ok_and(|h| h.keys_set_here()) {
                    return None;
                }
                let current = self.settings.shortcuts.get(action).to_owned();
                let keys = self.hotkeys.as_ref().ok().and_then(|h| h.assigned(action))?;
                let asked = shortcuts::label(&current);
                let same = |a: &str, b: &str| a.replace([' ', '+'], "").eq_ignore_ascii_case(&b.replace([' ', '+'], ""));
                (!same(&asked, &keys)).then(|| format!("Your desktop set it to {keys}"))
            }
            _ => None,
        }
    }

    /// The size recordings come out at with the chosen resolution, when the
    /// display is known.
    pub(crate) fn recorded_size(&self) -> Option<(u32, u32)> {
        capture::frame_size(&self.video_source(), self.settings.video_size())
    }

    /// A bitrate that looks good for the recorded size, frame rate, and the
    /// codec chosen, in Mbps, rounded to something readable.
    pub(crate) fn recommended_mbps(&self) -> Option<u32> {
        let (w, h) = self.recorded_size()?;
        Some(recommended_mbps_for(w, h, self.settings.fps, self.settings.codec))
    }

    /// Keep the bitrate aligned with the user's persistent quality choice.
    /// Runs before each frame is drawn and before settings are saved, so a
    /// resolution, frame-rate, codec, aspect/crop or display change updates
    /// the number without another click. `Custom` is never overwritten.
    ///
    /// Old settings have no preset field (`None`): infer the level only when
    /// the stored number exactly matches a preset for the current picture;
    /// otherwise preserve it as Custom. New installs start as Balanced.
    pub(crate) fn reconcile_video_quality(&mut self) {
        let Some(recommended) = self.recommended_mbps() else { return };
        let preset = match self.settings.video_quality_preset {
            Some(preset) => preset,
            None => {
                let inferred = preset_index(self.settings.video_bitrate_mbps, recommended)
                    .map_or(settings::QualityPreset::Custom, settings::QualityPreset::from_index);
                self.settings.video_quality_preset = Some(inferred);
                inferred
            }
        };
        if let Some(mbps) = preset_mbps(preset, recommended) {
            self.settings.video_bitrate_mbps = mbps;
        }
    }

    /// The codec recordings use: AV1 or HEVC where chosen and something here
    /// records it with the encoder chosen ([`records_av1`], [`records_hevc`]),
    /// else H.264 (the note under Video codec says so). Not found out yet (it
    /// is at start): the chosen codec, and the capture makes H.264 itself
    /// where no encoder starts.
    pub(crate) fn recording_codec(&self) -> settings::VideoCodec {
        match (self.settings.codec, capture::av1_support_now()) {
            (settings::VideoCodec::Av1, Some(av1)) if !records_av1(av1, self.settings.encoder) => settings::VideoCodec::H264,
            (settings::VideoCodec::Hevc, _) if !capture::HEVC_RECORDING => settings::VideoCodec::H264,
            (settings::VideoCodec::Hevc, _)
                if capture::hevc_support_now().is_some_and(|hevc| !records_hevc(hevc, self.settings.encoder)) =>
            {
                settings::VideoCodec::H264
            }
            (codec, _) => codec,
        }
    }

    /// The bitrate recordings use, in Mbps: the one set, or where AV1/HEVC is
    /// set but recordings fall back to H.264 ([`Self::recording_codec`]), its
    /// H.264 match: a quality preset the same preset, any other bitrate the
    /// same detail.
    pub(crate) fn recording_mbps(&self) -> u32 {
        let (set, used) = (self.settings.codec, self.recording_codec());
        let mbps = self.settings.video_bitrate_mbps;
        if set == used {
            return mbps;
        }
        let rec = |c| self.recorded_size().map(|(w, h)| recommended_mbps_for(w, h, self.settings.fps, c));
        match (rec(set).and_then(|r| preset_index(mbps, r)), rec(used)) {
            (Some(i), Some(r)) => presets_for(r)[i],
            _ => ((mbps as f64 * bits_per_pixel(used) / bits_per_pixel(set)).round() as u32).max(1),
        }
    }

    /// One shortcut: its keys as keycaps (click, then press new ones), and
    /// a menu to turn it off or back to the default (to take it away, for
    /// one of the more Save clip ones). A Save clip one has its length
    /// between the two.
    fn shortcut_editor(&mut self, ui: &mut egui::Ui, action: ShortcutAction) {
        let listening = self.recording_shortcut.map(|(a, _)| a) == Some(action);
        let current = self.settings.shortcuts.get(action).to_owned();
        let default = settings::Shortcuts::default().get(action).to_owned();
        if listening {
            if Btn::ghost("取消").small().show(ui).clicked() {
                self.recording_shortcut = None;
            }
        } else {
            // Off by default: turning it off is going back.
            let added = matches!(action, ShortcutAction::MoreClip(_));
            let tip = if added { "关闭或移除" } else if default.is_empty() { "关闭" } else { "关闭或恢复默认" };
            let more = Btn::icon(Kind::Ghost, icon::DOTS_THREE).small().tip(tip).show(ui);
            ui_kit::menu_popup(&more, false, 240.0, |ui| {
                if Item::new("关闭").icon(icon::PROHIBIT).enabled(!current.is_empty()).show(ui).clicked() {
                    self.settings.shortcuts.set(action, String::new());
                }
                let def = shortcuts::keys(&default).map(|k| ui_kit::key_text(&k)).unwrap_or_default();
                if !default.is_empty() && Item::new("恢复默认").icon(icon::ARROW_COUNTER_CLOCKWISE).enabled(current != default).value(def).show(ui).clicked() {
                    self.settings.shortcuts.set(action, default.clone());
                }
                if let ShortcutAction::MoreClip(i) = action
                    && Item::new("移除").icon(icon::TRASH).danger().show(ui).clicked()
                {
                    let i = usize::from(i);
                    if i < self.settings.shortcuts.more_clips.len() {
                        self.settings.shortcuts.more_clips.remove(i);
                    }
                    // The ones after it move up a place.
                    self.recording_shortcut = None;
                }
            });
        }
        if action.saves_clip() {
            self.clip_length_field(ui, action);
        }
        let keys = shortcuts::keys(&current).unwrap_or_default();
        let tip = if listening { "请按下新快捷键（Esc 取消）" } else { "点击后按下新快捷键" };
        let r = ui_kit::keycaps(ui, &keys, listening).on_hover_text(tip);
        if r.clicked() {
            self.recording_shortcut = if listening { None } else { Some((action, None)) };
        }
        if listening {
            self.listen_for_shortcut(ui, action);
        }
    }

    /// While recording a shortcut: take the next key press (with its modifiers).
    pub(crate) fn listen_for_shortcut(&mut self, ui: &mut egui::Ui, action: ShortcutAction) {
        let pressed = ui.input_mut(|i| {
            let mut found = None;
            i.events.retain(|e| match e {
                egui::Event::Key { key, pressed: true, modifiers, .. } if found.is_none() => {
                    found = Some((*key, *modifiers));
                    false
                }
                _ => true,
            });
            found
        });
        let Some((key, mods)) = pressed else { return };
        if key == egui::Key::Escape && mods.is_none() {
            self.recording_shortcut = None;
            return;
        }
        match shortcuts::from_press(key, mods) {
            Ok(text) => {
                // Taking a shortcut another action uses moves it here.
                for other in self.settings.shortcuts.actions() {
                    if other != action && self.settings.shortcuts.get(other) == text {
                        self.settings.shortcuts.set(other, String::new());
                    }
                }
                self.settings.shortcuts.set(action, text);
                self.recording_shortcut = None;
                self.toast_icon(icon::KEYBOARD, "Shortcut changed");
            }
            Err(e) => self.recording_shortcut = Some((action, Some(e))),
        }
    }

    /// Expected size of `secs` of capture: video at the target bitrate plus every
    /// audio track the current sources record. The encoder aims for that bitrate
    /// on average, spending less on a still screen and more on fast motion.
    pub(crate) fn estimated_bytes(&self, secs: f64) -> f64 {
        let tracks = capture::sources::track_layout(&self.capture_sources()).0.len() as f64;
        let bits_per_s = self.recording_mbps() as f64 * 1e6 + tracks * capture::AUDIO_BITRATE as f64;
        // ~1% for the container.
        bits_per_s / 8.0 * secs * 1.01
    }

    fn reset_dialog(&mut self, ctx: &egui::Context) {
        if !self.confirm_reset {
            return;
        }
        let modal = ui_kit::dialog(ctx, "reset_settings", 400.0, |ui| {
            ui_kit::dialog_title(ui, "确定重置所有设置？");
            ui_kit::dialog_text(ui, "回放、视频、保存和快捷键设置将恢复默认值。已保存的片段、目录、场景采集源和推流密钥会保留。");
            ui_kit::dialog_buttons(ui, |ui| {
                if ui.add(ui_kit::danger_button("重置")).clicked() {
                    let mut fresh = settings::RecordSettings::default();
                    fresh.output_dir = self.settings.output_dir.clone();
                    fresh.game_folders = std::mem::take(&mut self.settings.game_folders);
                    fresh.keep_presets_from(&mut self.settings);
                    fresh.camera_controls = std::mem::take(&mut self.settings.camera_controls);
                    fresh.save_sound.custom = std::mem::take(&mut self.settings.save_sound.custom);
                    fresh.library_sort = self.settings.library_sort;
                    fresh.stream.destinations = std::mem::take(&mut self.settings.stream.destinations);
                    // Not a setting: a star asked for and answered stays answered.
                    fresh.star = std::mem::take(&mut self.settings.star);
                    self.settings = fresh;
                    self.confirm_reset = false;
                    ui.ctx().set_theme(self.settings.theme.preference());
                    self.toast_icon(icon::ARROW_COUNTER_CLOCKWISE, "已恢复默认设置");
                }
                if ui.add(ui_kit::button("取消", false).ghost()).clicked() {
                    self.confirm_reset = false;
                }
            });
        });
        if modal.dismissed() {
            self.confirm_reset = false;
        }
    }

    /// Clip names, a page of the Clips pane's (its heading has the way
    /// back): what your clips will be called, then a card per game you turn
    /// on, with what it needs; osu!'s parts in the order they're joined,
    /// dragged or moved with the arrows, each on or off.
    fn naming_page(&mut self, ui: &mut egui::Ui) {
        // Esc, or the panel, goes back.
        if !ui_kit::overlay_open(ui.ctx()) && !ui.ctx().egui_wants_keyboard_input() && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.naming_open = false;
        }
        let width = ui.available_width();
        ui_kit::scroll(ui, "naming_page", |ui| {
            ui.vertical(|ui| {
                ui.set_width(width);
                let p = theme::pal(ui);
                let t = self.settings.game_titles.clone();
                ui.add(egui::Label::new(theme::text("对于支持游戏事件的游戏，片段将按局内精彩事件自动命名；无事件片段则保留时间戳。", 13.5, W::Regular).color(p.text2)).wrap());
                ui.add_space(18.0);
                ui.label(theme::text("片段命名示例", 13.0, W::Semibold).color(p.text2));
                ui.add_space(6.0);
                egui::Frame::new().fill(p.raise).corner_radius(8).inner_margin(egui::Margin::symmetric(0, 4)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let examples = [
                        ("Counter-Strike 2", t.cs2, "3 kills on Mirage".to_owned()),
                        ("Dota 2", t.dota2, "Rampage as Juggernaut".to_owned()),
                        ("League of Legends", t.league, "Pentakill as Jinx".to_owned()),
                        ("osu!", t.osu, crate::osu_plays::example(&t)),
                    ];
                    for (game, on, ex) in examples {
                        ui.horizontal(|ui| {
                            ui.set_min_height(38.0);
                            ui.add_space(16.0);
                            let text = if on && !ex.is_empty() { ex } else { "14.51.07".to_owned() };
                            let c = if on { p.text } else { p.text3 };
                            let room = (ui.available_width() - 150.0).max(60.0);
                            ui.label(ui_kit::single_line_job(&text, theme::font(13.5, if on { W::Medium } else { W::Regular }), c, room));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.add_space(16.0);
                                ui.label(theme::text(game, 12.0, W::Regular).color(p.text3));
                            });
                        });
                    }
                });
                ui.add_space(22.0);
                ui.label(theme::text("Games", 13.0, W::Semibold).color(p.text2));
                ui.add_space(6.0);
                let tt = &mut self.settings.game_titles;
                game_card(ui, "Counter-Strike 2", &mut tt.cs2, "Kills, headshots and aces", Some("A small file goes in the game's cfg folder. Restart the game after turning this on."));
                game_card(ui, "Dota 2", &mut tt.dota2, "Kills and streaks", Some("Restart the game after turning this on, and add -gamestateintegration to its launch options."));
                game_card(ui, "League of Legends", &mut tt.league, "Kills and multikills", None);
                game_card(ui, "osu!", &mut tt.osu, "The play on screen longest in the clip", Some("Scores need tosu running. Without it, osu! stable clips get the map's name only."));
                let shown = theme::toggle(ui.ctx(), egui::Id::new("osu_parts_shown"), tt.osu, theme::NORMAL);
                if shown > 0.0 {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.add_space(4.0);
                        ui.label(theme::text("In osu! names", 12.5, W::Semibold).color(p.text2));
                        ui.label(theme::text("按拼接顺序排列", 12.5, W::Regular).color(p.text3));
                    });
                    ui.add_space(6.0);
                    ui.scope(|ui| {
                        ui.multiply_opacity(shown);
                        osu_parts_editor(ui, tt);
                    });
                }
                ui.add_space(28.0);
            });
        });
    }
}

/// A pane in the panel: its icon and name, as Clips lists its games, the
/// chosen one a shade darker than the card. `found`, while searching: whether
/// the search found something in it (it's lit, else dimmed). `locked`: why
/// its settings can't change now (a lock at its end).
fn pane_row(ui: &mut egui::Ui, pane: Pane, chosen: bool, found: Option<bool>, locked: Option<&str>) -> egui::Response {
    let p = theme::pal(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), egui::Sense::hover());
    let resp = ui.interact(rect, egui::Id::new(("settings_pane", pane.label())), egui::Sense::click());
    let hv = theme::toggle(ui.ctx(), resp.id.with("hv"), resp.hovered(), theme::FAST);
    let on = theme::toggle(ui.ctx(), resp.id.with("on"), chosen, theme::NORMAL);
    let lit = theme::toggle(ui.ctx(), resp.id.with("lit"), found == Some(true), theme::FAST);
    let dim = theme::toggle(ui.ctx(), resp.id.with("dim"), found == Some(false), theme::FAST);
    if hv > 0.0 && !chosen {
        ui.painter().rect_filled(rect, ui_kit::RADIUS, theme::fade(p.sb_hover, hv));
    }
    if on > 0.0 {
        ui.painter().rect_filled(rect, ui_kit::RADIUS, theme::fade(p.sb_sel, on));
    }
    let rest = theme::mix(theme::mix(p.text2, p.text3, dim), p.text, lit);
    let text = theme::mix(theme::mix(rest, p.text, hv), p.text, on);
    let lead = Pos2::new(rect.left() + 8.0 + 11.0, rect.center().y);
    ui.painter().text(lead, Align2::CENTER_CENTER, pane.icon(), FontId::new(17.0, theme::fill_family()), text);
    let w = if chosen { W::Medium } else { W::Regular };
    ui.painter().text(Pos2::new(lead.x + 22.0, rect.center().y), Align2::LEFT_CENTER, pane.label(), theme::font(13.5, w), text);
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    match locked {
        Some(why) => {
            ui.painter().text(Pos2::new(rect.right() - 12.0, rect.center().y), Align2::RIGHT_CENTER, icon::LOCK_SIMPLE, FontId::proportional(13.0), p.text3);
            resp.on_hover_text(why)
        }
        None => resp,
    }
}

/// A game on the Clip names page: its switch, what it names, what it needs.
fn game_card(ui: &mut egui::Ui, game: &str, on: &mut bool, what: &str, setup: Option<&str>) {
    let p = theme::pal(ui);
    let frame = egui::Frame::new().fill(p.raise).corner_radius(8).inner_margin(egui::Margin { left: 16, right: 16, top: 12, bottom: 12 });
    ui_kit::eased_frame(ui, egui::Id::new(("game_card", game)), frame, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(theme::text(game, 14.0, W::Medium).color(if *on { p.text } else { p.text2 }));
                ui.label(theme::text(what, 12.5, W::Regular).color(p.text3));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui_kit::switch(ui, on));
        });
        if let (Some(s), true) = (setup, *on) {
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(theme::ic(icon::INFO, 13.0).color(p.text3));
                ui.add(egui::Label::new(theme::text(s, 12.5, W::Regular).color(p.text3)).wrap());
            });
        }
    });
    ui.add_space(8.0);
}

/// The parts of an osu! clip's name, in a recessed list: each on or off,
/// in the order they're joined. Drag a row by its grip (the others slide out
/// of the way), or move it with the arrows that show on hover.
fn osu_parts_editor(ui: &mut egui::Ui, t: &mut crate::settings::GameTitles) {
    use crate::settings::OsuPart;
    const ROW: f32 = 42.0;
    let p = theme::pal(ui);
    let parts = t.osu_parts();
    let drag_id = egui::Id::new("osu_parts_drag");
    // The part being dragged, and how far below its top it was grabbed.
    let mut dragging: Option<(OsuPart, f32)> = ui.data(|d| d.get_temp(drag_id));
    let mut order = parts.clone();
    let mut swap: Option<(usize, usize)> = None;
    egui::Frame::new().fill(p.well).corner_radius(6).inner_margin(egui::Margin::same(3)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let w = ui.available_width();
        let (area, _) = ui.allocate_exact_size(egui::vec2(w, ROW * parts.len() as f32), egui::Sense::hover());
        let top = area.top();
        let pointer_y = ui.input(|i| i.pointer.latest_pos()).map(|p| p.y);
        for (i, part) in parts.iter().enumerate() {
            // Where it sits: it slides there (the dragged one follows the pointer).
            let target = top + i as f32 * ROW;
            let is_drag = dragging.is_some_and(|(d, _)| d == *part);
            let y = match (dragging, pointer_y) {
                (Some((d, grab)), Some(py)) if d == *part => (py - grab).clamp(top, top + (parts.len() - 1) as f32 * ROW),
                _ => theme::value(ui.ctx(), egui::Id::new(("osu_part_y", *part as u8)), target - top, theme::NORMAL) + top,
            };
            let rect = egui::Rect::from_min_size(egui::pos2(area.left(), y), egui::vec2(w, ROW));
            let hovered = ui.rect_contains_pointer(rect) && dragging.is_none();
            let hv = theme::toggle(ui.ctx(), egui::Id::new(("osu_part_hv", *part as u8)), hovered, theme::FAST);
            let layer = if is_drag { egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("osu_drag")) } else { ui.layer_id() };
            let painter = ui.ctx().layer_painter(layer);
            if is_drag {
                let shadow = egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(90) };
                painter.add(shadow.as_shape(rect, 5));
                painter.rect_filled(rect, 5, p.pop);
            } else if hv > 0.0 {
                painter.rect_filled(rect, 5, theme::fade(p.sel, hv));
            }
            if i > 0 && dragging.is_none() {
                painter.hline(rect.left() + 34.0..=rect.right() - 8.0, rect.top(), egui::Stroke::new(1.0, p.line));
            }
            // The grip.
            let grip = egui::Rect::from_min_size(rect.min + egui::vec2(4.0, 6.0), egui::vec2(22.0, 30.0));
            let gr = ui.interact(grip, egui::Id::new(("osu_grip", *part as u8)), egui::Sense::drag()).on_hover_cursor(egui::CursorIcon::Grab).on_hover_text("Drag to reorder");
            painter.text(grip.center(), egui::Align2::CENTER_CENTER, icon::DOTS_SIX_VERTICAL, egui::FontId::proportional(16.0), if gr.hovered() || is_drag { p.text2 } else { p.text3 });
            if gr.drag_started()
                && let Some(py) = pointer_y
            {
                dragging = Some((*part, py - target));
            }
            let on = t.osu_on(*part);
            // The part as it reads, then its name.
            let sample = match part {
                OsuPart::Pp => "412pp",
                OsuPart::Misses => "FC",
                OsuPart::Accuracy => "98.52%",
                OsuPart::Mods => "+HDDT",
                OsuPart::Stars => "7.83★",
                OsuPart::Map if t.osu_artist => "xi - FREEDOM DiVE",
                OsuPart::Map => "FREEDOM DiVE",
            };
            let sc = if on { p.text } else { p.text3 };
            let sg = painter.layout_no_wrap(sample.to_owned(), theme::font(13.0, if on { W::Semibold } else { W::Medium }), sc);
            let sx = rect.left() + 34.0;
            let sw = sg.size().x;
            painter.galley(egui::pos2(sx, rect.center().y - sg.size().y / 2.0), sg, sc);
            if !on {
                painter.hline(sx..=sx + sw, rect.center().y, egui::Stroke::new(1.0, p.line2));
            }
            painter.text(egui::pos2(sx + 150.0, rect.center().y), egui::Align2::LEFT_CENTER, part.label(), theme::font(12.5, W::Regular), p.text3);
            // Its switch, "With the artist" for the map, and ↑ ↓ on hover.
            let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(egui::vec2(8.0, 0.0))).layout(egui::Layout::right_to_left(egui::Align::Center)));
            cui.spacing_mut().item_spacing.x = 4.0;
            let mut v = on;
            if ui_kit::switch(&mut cui, &mut v).changed() {
                *t.osu_on_mut(*part) = v;
            }
            if *part == OsuPart::Map && on {
                cui.add_space(4.0);
                let artist = t.osu_artist;
                if Btn::new(if artist { Kind::On } else { Kind::Ghost }, "With the artist").small().show(&mut cui).clicked() {
                    t.osu_artist = !artist;
                }
            }
            if hv > 0.0 {
                cui.multiply_opacity(hv);
                if Btn::icon(Kind::Ghost, icon::ARROW_DOWN).small().enabled(i + 1 < parts.len()).tip("Move down").show(&mut cui).clicked() {
                    swap = Some((i, i + 1));
                }
                if Btn::icon(Kind::Ghost, icon::ARROW_UP).small().enabled(i > 0).tip("Move up").show(&mut cui).clicked() {
                    swap = Some((i, i - 1));
                }
            }
        }
        // While dragging, the part moves to where the pointer is.
        if let Some((part, grab)) = dragging {
            if ui.input(|i| i.pointer.primary_down()) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                if let (Some(py), Some(from)) = (pointer_y, order.iter().position(|p| *p == part)) {
                    let to = (((py - grab - top) / ROW).round().max(0.0) as usize).min(order.len() - 1);
                    if to != from {
                        let moved = order.remove(from);
                        order.insert(to, moved);
                        t.osu_order = order.clone();
                    }
                }
            } else {
                dragging = None;
            }
        }
    });
    if let Some((a, b)) = swap {
        order.swap(a, b);
        t.osu_order = order;
    }
    ui.data_mut(|d| match dragging {
        Some(v) => {
            d.insert_temp(drag_id, v);
        }
        None => d.remove::<(OsuPart, f32)>(drag_id),
    });
}

/// Blend's tips: how each frame's pictures are weighed (Settings, and Export
/// in the editor).
pub const BLEND_TIP: &str = "每帧中各张画面的权重。均匀：每张一样重，画面只呈现自己那一刻，运动拖影到下一帧处利落结束。柔和：帧中间时刻权重最大，向两侧逐渐减弱，前后帧衔接更顺滑，但会稍微模糊一点。";
pub const BLEND_EVEN_TIP: &str = "每张画面权重相同，拖影边界更清晰";
pub const BLEND_SOFT_TIP: &str = "帧中间权重最大、向两侧渐弱，更顺滑也稍柔和";

/// Resolution's tip.
const RESOLUTION_TIP: &str = "Lower makes smaller files that are quicker to share. Native keeps every pixel of your display. 1080p is 1920×1080 widescreen and 1080×1920 upright. A custom size records at exactly the width and height you give it, whatever your display is.";

/// A custom size's shape, as a ratio when it's a readable one ("16:9",
/// "64:27"), else to two places ("1.78:1").
fn ratio_label(w: u32, h: u32) -> String {
    let gcd = |mut a: u32, mut b: u32| {
        while b != 0 {
            (a, b) = (b, a % b);
        }
        a.max(1)
    };
    let g = gcd(w, h);
    let (rw, rh) = (w / g, h / g);
    if rw <= 99 && rh <= 99 { format!("{rw}:{rh}") } else { format!("{:.2}:1", w as f64 / h.max(1) as f64) }
}

/// Aspect ratio's way to Sources, where the screen's put in the video.
const SHAPE_GO: &str = "在「采集源」中调整适应、填充或拉伸";

/// Aspect ratio's tip.
const SHAPE_TIP: &str = "用与显示器不同的宽高比录制，例如从带鱼屏裁出 16:9，或为手机录制 9:16。之后所有录像和片段都使用这个比例；自定义尺寸有独立的形状。屏幕画面在视频中怎样摆放由「采集源」页面决定：在预览上拖动可显示裁剪区域的其他部分或缩小画面（按住 Shift 拉伸）；右键可让全部画面适应、铺满或拉伸到视频。选择「与屏幕相同」时，适应、填充和拉伸用于处理游戏在录制期间更改屏幕分辨率（例如游戏使用拉伸分辨率）的情况。";

/// What finds Resolution in the search.
const RESOLUTION_WORDS: &[&str] = &["resolution", "height", "width", "size", "custom size", "native"];
/// What finds Aspect ratio in the search.
const SHAPE_WORDS: &[&str] = &["aspect ratio", "shape", "same as screen", "16:9", "21:9", "9:16", "4:3", "ultrawide", "vertical", "crop", "fill", "fit", "stretched res", "stretch res", "black bars"];
/// What finds Frame rate in the search.
const FPS_WORDS: &[&str] = &["frame rate", "fps"];
/// What finds Video codec in the search.
const CODEC_WORDS: &[&str] = &["video codec", "codec", "av1", "h.264", "h264", "avc", "hevc", "h.265", "h265"];
/// What finds Quality in the search.
const QUALITY_WORDS: &[&str] = &["quality", "bitrate", "mbps"];
/// What finds Frame blending in the search.
const BLEND_WORDS: &[&str] = &["frame blending", "motion blur"];
/// What finds where to stream, and what each place is sent, in the search.
const STREAM_WORDS: &[&str] = &["streaming", "go live", "live", "twitch", "youtube", "kick", "stream key", "rtmp", "rtmps", "server", "multistream", "restream", "broadcast", "stream quality", "stream resolution", "stream frame rate", "stream bitrate", "kbps"];
/// What finds Encoder in the search.
const ENCODER_WORDS: &[&str] = &["encoder", "hardware", "software", "gpu"];
/// What finds File format in the search.
const FORMAT_WORDS: &[&str] = &["file format", "mp4", "mov", "container"];
/// What finds Pause while Steam records in the search.
const STEAM_WORDS: &[&str] = &["pause while steam records", "steam", "game recording", "background recording"];
const STEAM_TIP: &str = "While Steam's own Game Recording is recording a game, HasteClip stops clipping, so the game isn't recorded twice. When Steam stops, clipping starts again, if it was on. Start clipping yourself to clip anyway: it stays on until Steam's next recording. Recording and going live aren't paused.";

/// The screen capture setting shows: Windows, where there's a choice.
const SCREEN_CAPTURE: bool = cfg!(target_os = "windows");
const SCREEN_CAPTURE_WORDS: &[&str] = &["screen capture", "desktop duplication", "dxgi", "windows graphics capture", "yellow border", "capture method", "屏幕捕获", "捕获方式", "桌面复制", "黄色边框"];
const SCREEN_CAPTURE_TIP: &str = "选择如何捕获整个屏幕。\n\n自动：在 Windows 10 上优先使用 Desktop Duplication（不会出现黄色边框）；在 Windows 11 上使用 Windows Graphics Capture（系统会自行隐藏捕获边框）。\n\nDesktop Duplication：不显示黄色边框；但无法捕获连接在另一块显卡上的显示器（笔记本上很常见）。遇到这种情况请改用 Windows Graphics Capture。\n\nWindows Graphics Capture：兼容性更广；在 Windows 10 上捕获时屏幕周围会显示黄色边框。\n\n此设置只用于捕获整个屏幕；游戏和应用始终使用 Windows Graphics Capture 捕获。";

/// The screen capture setting's note, and whether it's a warning: how the
/// screen is being recorded (`in_use`, while it is), else what the choice
/// means here (`auto_duplicates`: Windows 10, where Automatic picks Desktop
/// Duplication). Recording games and apps (`apps`), the setting doesn't apply.
fn screen_capture_note(choice: settings::ScreenCapture, apps: bool, in_use: Option<capture::ScreenCaptureInUse>, auto_duplicates: bool) -> (String, bool) {
    use settings::ScreenCapture::*;
    if let Some(u) = in_use {
        return match (u.duplication, u.fell_back) {
            (true, _) => ("正在使用 Desktop Duplication 捕获：无黄色边框".into(), false),
            (false, true) => ("当前显示器暂不支持 Desktop Duplication，已临时回退到 Windows Graphics Capture".into(), true),
            (false, false) if auto_duplicates => ("正在使用 Windows Graphics Capture：Windows 10 下会显示黄色边框".into(), false),
            (false, false) => ("正在使用 Windows Graphics Capture 捕获".into(), false),
        };
    }
    if apps {
        return ("仅用于屏幕捕获；游戏和应用固定使用 Windows Graphics Capture".into(), false);
    }
    let note = match choice {
        Auto if auto_duplicates => "此处将自动使用 Desktop Duplication：无黄色边框",
        Auto => "此处将自动使用 Windows Graphics Capture",
        Duplication => "HasteClip 默认方式：无黄色边框；无法捕获接在另一块显卡上的显示器",
        Wgc if auto_duplicates => "在 Windows 10 下屏幕周围会显示黄色边框",
        Wgc => "兼容性更广的现代捕获方式",
    };
    (note.into(), false)
}

/// What going into a video of `shape` as `framing` says (`None`: placed by
/// hand) does to a `w`×`h` screen (`what` it is: "screen", "crop"), in
/// words: its middle and what's cut off, or where the bars are.
fn framing_note(framing: Option<settings::Framing>, shape: capture::Shape, (w, h): (u32, u32), what: &str) -> String {
    let Some(framing) = framing else { return "已在「采集源」页面手动摆放屏幕画面".to_owned() };
    if same_shape(shape, (w, h)) {
        return format!("当前 {w}×{h} 的{what}已经与视频比例一致");
    }
    let wider = w as f64 / h.max(1) as f64 > shape.w as f64 / shape.h.max(1) as f64;
    match framing {
        settings::Framing::Fill => {
            let (sw, sh) = capture::Shape { framing: capture::Framing::Fill, ..shape }.of(w, h);
            let cut = if wider { "左右两侧" } else { "上下两端" };
            format!("取 {w}×{h} {what}中间的 {sw}×{sh}，{cut}被裁掉")
        }
        settings::Framing::Fit => format!("保留全部 {w}×{h} {what}，{}留黑边", if wider { "上下" } else { "左右" }),
        settings::Framing::Stretch => format!("把全部 {w}×{h} {what} {}到视频的比例", if wider { "横向压缩" } else { "纵向拉伸" }),
    }
}

/// What Fit, Fill or Stretch (`None`: placed by hand) does in a video of
/// the screen's own shape, in words: it's for a game that changes the
/// screen's resolution while it's recorded, or for a game's window of
/// another shape (recording games and apps, `apps`).
fn changed_shape_note(framing: Option<settings::Framing>, apps: bool) -> String {
    let Some(framing) = framing else { return "已在「采集源」页面手动摆放屏幕画面".to_owned() };
    let game = if apps { "形状与显示器不同的游戏窗口" } else { "录制期间改变屏幕分辨率的游戏" };
    let how = match framing {
        settings::Framing::Fit => "会按比例完整放入画面，空余处留黑边",
        settings::Framing::Fill => "会铺满视频，超出部分被裁掉",
        settings::Framing::Stretch => "会被拉伸铺满视频",
    };
    format!("{game} {how}")
}

/// Whether a `w`×`h` picture is the shape's shape, near enough.
fn same_shape(shape: capture::Shape, (w, h): (u32, u32)) -> bool {
    let wanted = shape.w as f64 / shape.h.max(1) as f64;
    (w as f64 / h.max(1) as f64 / wanted - 1.0).abs() < 0.01
}

/// Even or Soft: the one clicked, if one was.
fn blend_shape_field(ui: &mut egui::Ui, now: settings::BlendShape) -> Option<settings::BlendShape> {
    let opts = [Seg { icon: None, label: "均匀", tip: Some(BLEND_EVEN_TIP) }, Seg { icon: None, label: "柔和", tip: Some(BLEND_SOFT_TIP) }];
    let chosen = usize::from(now == settings::BlendShape::Soft);
    ui_kit::segmented_opts(ui, "blend_shape", &opts, chosen, None, ui.is_enabled()).map(|i| if i == 0 { settings::BlendShape::Even } else { settings::BlendShape::Soft })
}

/// What the aspect ratio is called when it's the screen's own.
const SAME_AS_SCREEN: &str = "与屏幕相同";

/// "48 MB", "1.2 GB".
/// The stream's frame rate, explained.
const STREAM_FPS_TIP: &str = "The stream's frames are your recording's own frames (or, with frame blending, the blend of all of them in each), so only rates your frame rate divides into evenly are offered: anything else would show some frames longer than others, and motion would stutter. Change the frame rate in Video to have others.";
/// The stream's bitrate, explained.
const STREAM_BITRATE_TIP: &str = "How much the stream sends each second, all the time. More looks better in fast motion, but your upload has to keep up with all of it, for every place at once, with room to spare. It doesn't change the stream's size or frame rate.";

/// A place's picture size: as clips are, or a height of its own.
fn stream_resolution_field(ui: &mut egui::Ui, i: usize, d: &mut StreamDestination, recorded: Option<(u32, u32)>) {
    const HEIGHTS: [u32; 5] = [1440, 1080, 900, 720, 480];
    let mut choices = vec![Choice::new("As clips are").note(recorded.map_or(String::new(), |(w, h)| format!("{w}×{h}")))];
    choices.extend(HEIGHTS.iter().map(|h| Choice::new(format!("{h}p"))));
    let now = if d.height == 0 { Some(0) } else { HEIGHTS.iter().position(|h| *h == d.height).map(|i| i + 1) };
    let number = if d.height == 0 { recorded.map_or(1080, |(w, h)| w.min(h)) } else { d.height };
    let id = format!("stream_resolution_{i}");
    let field = ChoiceField { id: &id, choices, custom: Some(ui_kit::Custom { unit: "p", range: 144..=2160, note: "any height" }), width: 150.0 };
    match field.show(ui, now, number) {
        Some(Chosen::Choice(0)) => d.height = 0,
        Some(Chosen::Choice(k)) => d.height = HEIGHTS[k - 1],
        Some(Chosen::Number(h)) => d.height = h & !1,
        None => {}
    }
}

/// A place's frame rate: only the rates the recording's divides into
/// evenly (`capture::stream::stream_rates`), so each stream frame is one of
/// its frames (or their blend) and motion stays even.
fn stream_fps_field(ui: &mut egui::Ui, i: usize, d: &mut StreamDestination, rates: &[u32], rec_fps: u32) {
    let now = capture::stream::stream_rate(rec_fps, d.fps);
    let choices = rates.iter().map(|r| Choice::new(format!("{r} fps"))).collect();
    let id = format!("stream_fps_{i}");
    let field = ChoiceField { id: &id, choices, custom: None, width: 110.0 };
    if let Some(Chosen::Choice(k)) = field.show(ui, rates.iter().position(|r| *r == now), now) {
        d.fps = rates[k];
    }
}

/// What a place's frame rate is, in a few words: what it's made of.
fn stream_fps_note(rec_fps: u32, fps: u32, looks: u32) -> String {
    let every = rec_fps / fps.max(1);
    match (every > 1, looks > 1) {
        (false, true) => format!("Blended from {} fps, as your clips are", rec_fps * looks),
        (false, false) => "As your clips are".to_owned(),
        (true, true) => format!("Each frame blends {every} of your {rec_fps} fps"),
        (true, false) => format!("Each frame one in {every} of your {rec_fps} fps"),
    }
}

/// A place's bitrate: typed, or one of the usual ones.
fn stream_bitrate_field(ui: &mut egui::Ui, i: usize, d: &mut StreamDestination) {
    let field = ValueField {
        id: egui::Id::new(("vf_stream_kbps", i)),
        value: f64::from(d.kbps),
        decimals: 0,
        range: 500.0..=51_000.0,
        unit: "kbps",
        width: 124.0,
        hint: "Any bitrate from 500 to 51,000 kbps",
        presets: [3000, 4500, 6000, 8000, 12_000, 20_000].into_iter().map(|k| Preset::new(format!("{k} kbps"), f64::from(k))).collect(),
    };
    if let Some(v) = field.show(ui) {
        d.kbps = v as u32;
    }
}

/// What a place's bitrate takes of your upload (all of it, the whole
/// time, with its sound), and whether it's more than its service takes.
fn stream_bitrate_note(d: &StreamDestination) -> (String, bool) {
    let most = match d.service {
        StreamService::Twitch => Some(6000),
        StreamService::Kick => Some(8000),
        StreamService::YouTube | StreamService::Custom => None,
    };
    match most.filter(|m| d.kbps > *m) {
        Some(m) => (format!("{} takes up to {} kbps from most channels: more may not get through", d.service.label(), m), true),
        None => (format!("Takes about {} Mbps of your upload", mbps_words(f64::from(d.kbps + 192) / 1000.0)), false),
    }
}

/// Megabits a second, as said: "6.2", "18".
fn mbps_words(v: f64) -> String {
    if v < 10.0 { format!("{v:.1}") } else { format!("{v:.0}") }
}

pub(crate) fn human_bytes(b: f64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = MB * 1024.0;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= 10.0 * MB {
        format!("{:.0} MB", b / MB)
    } else {
        format!("{:.1} MB", b / MB)
    }
}

/// A length in words, for sentences: "30 seconds", "2 minutes 30 seconds", "1 hour".
pub(crate) fn length_words(secs: u32) -> String {
    let plural = |n: u32, unit: &str| format!("{n} {unit}");
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    let parts: Vec<String> = [(h, "小时"), (m, "分钟"), (s, "秒")].into_iter().filter(|(n, _)| *n > 0).map(|(n, u)| plural(n, u)).collect();
    if parts.is_empty() { "0 秒".into() } else { parts.join(" ") }
}

/// A bitrate rounded to something readable: whole Mbps under 20, else to 5.
pub(crate) fn round_mbps(mbps: f64) -> u32 {
    if mbps < 20.0 { (mbps.round() as u32).max(2) } else { ((mbps / 5.0).round() * 5.0) as u32 }
}

/// Bits a pixel a frame that Balanced gives `codec`.
fn bits_per_pixel(codec: settings::VideoCodec) -> f64 {
    match codec {
        settings::VideoCodec::H264 => 0.12,
        settings::VideoCodec::Av1 => 0.075,
        settings::VideoCodec::Hevc => 0.09,
    }
}

pub(crate) fn recommended_mbps_for(w: u32, h: u32, fps: u32, codec: settings::VideoCodec) -> u32 {
    round_mbps(w as f64 * h as f64 * fps as f64 * bits_per_pixel(codec) / 1e6)
}

/// The quality presets for the recommended (Balanced) bitrate `r`:
/// Smaller, Balanced and High.
fn presets_for(r: u32) -> [u32; 3] {
    [round_mbps(r as f64 * 0.5), r, round_mbps(r as f64 * 2.0)]
}

/// Which preset `mbps` is for the recommended bitrate `r`: Balanced first
/// where two are the same (a small picture's Smaller rounds up to 2, as
/// Balanced may), so Balanced carries over as Balanced.
pub(crate) fn preset_index(mbps: u32, r: u32) -> Option<usize> {
    let presets = presets_for(r);
    [1, 0, 2].into_iter().find(|&i| presets[i] == mbps)
}

/// The actual Mbps of a built-in quality level for a recommended (Balanced)
/// bitrate; Custom has no derived value and keeps its typed number.
fn preset_mbps(preset: settings::QualityPreset, recommended: u32) -> Option<u32> {
    preset.index().map(|i| presets_for(recommended)[i])
}

/// Whether AV1 is recorded here with `encoder`: Hardware takes the graphics
/// card's encoder, Software SVT-AV1 on the CPU, Automatic either.
pub(crate) fn records_av1(av1: capture::Av1Support, encoder: settings::Encoder) -> bool {
    match encoder {
        settings::Encoder::Auto => av1.any(),
        settings::Encoder::Hardware => av1.hardware,
        settings::Encoder::Software => av1.software,
    }
}

/// Whether HEVC is recorded here with `encoder`: Hardware takes the graphics
/// card's encoder, Software the system/software encoder.
pub(crate) fn records_hevc(hevc: capture::HevcSupport, encoder: settings::Encoder) -> bool {
    match encoder {
        settings::Encoder::Auto => hevc.any(),
        settings::Encoder::Hardware => hevc.hardware,
        settings::Encoder::Software => hevc.software,
    }
}

/// What Video codec says under it, and whether it's a warning: where the
/// codec or encoder set isn't available here and recordings fall back.
fn codec_note(
    codec: settings::VideoCodec,
    encoder: settings::Encoder,
    av1: Option<capture::Av1Support>,
    hevc: Option<capture::HevcSupport>,
) -> (&'static str, bool) {
    match codec {
        settings::VideoCodec::H264 => ("兼容性最好，所有平台都能播放", false),
        settings::VideoCodec::Hevc => {
            if !capture::HEVC_RECORDING {
                return ("此平台暂不支持 HEVC 录制：录制将使用 H.264", true);
            }
            let Some(hevc) = hevc else { return ("正在检测 HEVC 编码器…", false) };
            if !hevc.any() {
                return ("当前电脑不支持 HEVC 编码：录制将使用 H.264", true);
            }
            match encoder {
                settings::Encoder::Hardware if !hevc.hardware => ("当前显卡不支持硬件 HEVC 编码：录制将使用 H.264（编码器选自动或软件可用系统编码器）", true),
                settings::Encoder::Auto if !hevc.hardware => ("当前显卡不支持硬件 HEVC 编码：将由软件编码", true),
                settings::Encoder::Software if !hevc.software => ("无可用软件 HEVC 编码器：录制将使用 H.264（编码器选自动或硬件可编 HEVC）", true),
                _ => ("同等画质下文件体积比 H.264 小约 25%，兼容性不如 H.264", false),
            }
        }
        settings::VideoCodec::Av1 => {
            let Some(av1) = av1 else { return ("正在检测 AV1 编码器…", false) };
            if !av1.any() {
                return ("当前电脑不支持 AV1 编码：录制将使用 H.264", true);
            }
            match encoder {
                settings::Encoder::Hardware if !av1.hardware => ("当前显卡不支持硬件 AV1 编码：录制将使用 H.264（编码器选自动或软件可用 CPU 编 AV1）", true),
                settings::Encoder::Auto if !av1.hardware => ("当前显卡不支持硬件 AV1 编码：将由 CPU 编码", true),
                settings::Encoder::Software if !av1.software => ("无可用软件 AV1 编码器：录制将使用 H.264（编码器选自动或硬件可编 AV1）", true),
                _ => ("同等画质下文件体积约小 35%", false),
            }
        }
    }
}

#[cfg(test)]
mod length_tests {
    use super::*;

    #[test]
    fn typed_lengths() {
        assert_eq!(length_words(150), "2 分钟 30 秒");
        assert_eq!(length_words(3600), "1 小时");
        assert_eq!(length_words(1), "1 秒");
    }

    #[test]
    fn readable_bitrates() {
        assert_eq!(round_mbps(12.4), 12);
        assert_eq!(round_mbps(26.5), 25);
        assert_eq!(round_mbps(0.4), 2);
    }
}

#[cfg(test)]
mod search_tests {
    use super::*;

    /// What a stretched-res player types finds the aspect ratio, in the
    /// Video group (the group used to have a list of its own, without it).
    #[test]
    fn searching_finds_the_aspect_ratio() {
        for q in ["aspect", "4:3", "stretched", "stretch res", "black bars"] {
            let f = Filter { q: q.to_owned() };
            assert!(f.shows(SHAPE_WORDS) && group_matches("Video", &f), "{q}");
        }
        // Nothing of Video's finds it.
        let f = Filter { q: "discord".to_owned() };
        assert!(!Pane::Video.groups().iter().any(|g| group_matches(g, &f)));
    }

    /// Video's settings are found in the group they're in on its pane.
    #[test]
    fn video_rows_are_found_in_their_groups() {
        let found = |q: &str| -> Vec<&str> {
            let f = Filter { q: q.to_owned() };
            Pane::Video.groups().iter().copied().filter(|g| group_matches(g, &f)).collect()
        };
        assert_eq!(found("resolution"), ["Video"]);
        assert_eq!(found("fps"), ["Motion"]);
        assert_eq!(found("bitrate"), ["File"]);
        assert_eq!(found("hardware"), ["File"]);
        assert_eq!(found("mp4"), ["File"]);
        assert_eq!(found("av1"), ["File"]);
        assert_eq!(found("hevc"), ["File"]);
        assert_eq!(found("codec"), ["File"]);
        if capture::frame_blending() {
            assert_eq!(found("motion blur"), ["Motion"]);
        }
        if SCREEN_CAPTURE {
            assert_eq!(found("yellow border"), ["Capture"]);
        }
    }

    #[test]
    fn quality_levels_scale_with_picture_and_codec() {
        let h264 = recommended_mbps_for(1920, 1080, 60, settings::VideoCodec::H264);
        let av1 = recommended_mbps_for(1920, 1080, 60, settings::VideoCodec::Av1);
        let hevc = recommended_mbps_for(1920, 1080, 60, settings::VideoCodec::Hevc);
        assert_eq!(h264, 15);
        assert_eq!(av1, 9);
        assert_eq!(hevc, 11);
        use settings::QualityPreset::*;
        assert_eq!(preset_mbps(Balanced, h264), Some(15));
        assert_eq!(preset_mbps(Balanced, av1), Some(9));
        assert_eq!(preset_mbps(High, h264), Some(30));
        assert_eq!(preset_mbps(High, av1), Some(18));
        assert_eq!(preset_mbps(Balanced, hevc), Some(11));
        assert_eq!(preset_mbps(Custom, h264), None);
        // 720p30: AV1's Smaller rounds up to its Balanced (2 Mbps both), and
        // Balanced still carries over as Balanced.
        let (h264, av1) = (recommended_mbps_for(1280, 720, 30, settings::VideoCodec::H264), recommended_mbps_for(1280, 720, 30, settings::VideoCodec::Av1));
        assert_eq!((h264, av1), (3, 2));
        assert_eq!(preset_index(2, av1), Some(1));
        assert_eq!(preset_index(42, h264), None);
        assert_eq!(preset_mbps(High, h264), Some(6));
        assert_eq!(preset_mbps(High, av1), Some(4));
        // A level is persisted across picture changes: its Mbps is derived
        // from the new recommendation, not kept from the old resolution/fps.
        assert_eq!(preset_mbps(High, recommended_mbps_for(1920, 1080, 120, settings::VideoCodec::H264)), Some(60));
        assert_eq!(preset_mbps(High, recommended_mbps_for(1280, 720, 60, settings::VideoCodec::H264)), Some(14));
    }

    /// AV1 is recorded with an encoder that has it: Automatic takes either.
    #[test]
    fn which_encoder_records_av1() {
        let card = capture::Av1Support { hardware: true, software: false };
        let cpu = capture::Av1Support { hardware: false, software: true };
        assert!(records_av1(card, settings::Encoder::Auto) && records_av1(card, settings::Encoder::Hardware) && !records_av1(card, settings::Encoder::Software));
        assert!(records_av1(cpu, settings::Encoder::Auto) && !records_av1(cpu, settings::Encoder::Hardware) && records_av1(cpu, settings::Encoder::Software));
        assert!(!records_av1(capture::Av1Support::default(), settings::Encoder::Auto));
    }

    /// HEVC uses the chosen kind of encoder where it has it, in particular
    /// the hardware encoder on a Windows graphics card.
    #[test]
    fn which_encoder_records_hevc() {
        let card = capture::HevcSupport { hardware: true, software: false };
        let software = capture::HevcSupport { hardware: false, software: true };
        assert!(records_hevc(card, settings::Encoder::Auto) && records_hevc(card, settings::Encoder::Hardware) && !records_hevc(card, settings::Encoder::Software));
        assert!(records_hevc(software, settings::Encoder::Auto) && !records_hevc(software, settings::Encoder::Hardware) && records_hevc(software, settings::Encoder::Software));
        assert!(!records_hevc(capture::HevcSupport::default(), settings::Encoder::Auto));
    }

    /// Every group is on one pane, and the search finds what moved in with
    /// another group's: Discord activity on App, saving by voice on Clipping.
    #[test]
    fn panes_hold_every_group_once() {
        let groups: Vec<&str> = Pane::ALL.iter().flat_map(|p| p.groups().iter().copied()).collect();
        let mut unique = groups.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), groups.len());
        let on = |q: &str| -> Vec<&str> {
            let f = Filter { q: q.to_owned() };
            Pane::ALL.into_iter().filter(|p| p.groups().iter().any(|g| group_matches(g, &f))).map(Pane::label).collect()
        };
        assert_eq!(on("discord"), ["应用"]);
        assert_eq!(on("license"), ["应用"]);
        assert_eq!(on("fps"), ["视频"]);
        assert_eq!(on("capacity"), ["片段库"]);
        assert_eq!(on("循环删除"), ["片段库"]);
        assert_eq!(on("自动清理"), ["片段库"]);
    }

    /// One aspect ratio and a screen of another shape: the way to Sources.
    #[test]
    fn shapes_alike_or_not() {
        let wide = capture::Shape { w: 16, h: 9, framing: capture::Framing::Fill };
        assert!(same_shape(wide, (1920, 1080)) && same_shape(wide, (1366, 768)));
        assert!(!same_shape(wide, (1280, 960)));
    }
}

#[cfg(test)]
mod ratio_tests {
    use super::*;

    #[test]
    fn exact_sizes_name_their_shape() {
        assert_eq!(ratio_label(1920, 1080), "16:9");
        assert_eq!(ratio_label(1080, 1350), "4:5");
        assert_eq!(ratio_label(2560, 1080), "64:27");
        assert_eq!(ratio_label(1366, 768), "1.78:1");
    }
}

#[cfg(test)]
mod screen_capture_tests {
    use super::*;
    use settings::ScreenCapture::*;

    /// While the screen is recorded, the note says how, and warns when
    /// Desktop Duplication couldn't be used; else what the choice does here.
    #[test]
    fn note_says_what_is_used() {
        let using = |duplication, fell_back| Some(capture::ScreenCaptureInUse { duplication, fell_back });
        assert_eq!(screen_capture_note(Auto, false, using(true, false), true).0, "正在使用 Desktop Duplication 捕获：无黄色边框");
        let (note, warn) = screen_capture_note(Duplication, false, using(false, true), true);
        assert!(warn && note.starts_with("当前显示器暂不支持 Desktop Duplication"), "{note}");
        assert!(screen_capture_note(Wgc, false, using(false, false), true).0.contains("黄色边框"));
        assert_eq!(screen_capture_note(Auto, false, None, true).0, "此处将自动使用 Desktop Duplication：无黄色边框");
        assert_eq!(screen_capture_note(Auto, false, None, false).0, "此处将自动使用 Windows Graphics Capture");
        assert!(screen_capture_note(Duplication, true, None, true).0.contains("游戏和应用"));
        assert!(!screen_capture_note(Duplication, false, None, false).1);
        assert!(screen_capture_note(Duplication, false, None, false).0.starts_with("HasteClip 默认方式"));
    }
}
