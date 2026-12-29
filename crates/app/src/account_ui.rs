//! Settings -> 账号: self-hosted account registration/login and cross-PC
//! configuration sync (`account.rs`).

use egui::{Sense, vec2};

use crate::account::{self, Event};
use crate::theme::{self, W, icon};
use crate::ui_kit::{self, Btn};
use crate::App;

/// Unused placeholder kept only if any caller references `PlansDialog` type.
#[derive(Default)]
pub(crate) struct PlansDialog;

/// What finds the Account pane in Settings' search.
pub(crate) const ACCOUNT_WORDS: &[&str] = &[
    "account", "sign in", "sign out", "log in", "register", "sync", "config",
    "server", "账号", "登录", "注册", "退出", "同步", "配置", "漫游", "服务器",
];

impl App {
    /// Each frame: handle background account & config-sync responses.
    pub(crate) fn pump_account(&mut self, ctx: &egui::Context) {
        for e in self.account.pump(ctx) {
            match e {
                Event::SignedIn(username) => {
                    self.account.ui_password.clear();
                    self.links.claim(&username);
                    self.links.look_now();
                    self.toast_icon(icon::USER_CIRCLE_CHECK, format!("已登录：{username}"));
                }
                Event::SignedOut => {
                    self.toast_error("账号登录状态已失效，请在「设置 → 账号」中重新登录");
                }
                Event::MeUpdated => {
                    if self.account.me.as_ref().is_some_and(|m| m.has_config)
                        && self.account.ui_prompt_sync
                    {
                        self.account.ui_prompt_sync = false;
                        self.toast_icon(
                            icon::CLOUD_ARROW_DOWN,
                            "检测到云端已有备份配置，可在「设置 → 账号」一键拉取同步",
                        );
                    } else {
                        self.toast_icon(icon::CHECK_CIRCLE, "已刷新账号信息");
                    }
                }
                Event::ConfigUploaded { updated_at, bytes } => {
                    let when = account::date_of(&updated_at).unwrap_or(updated_at);
                    self.toast_icon(
                        icon::CLOUD_ARROW_UP,
                        format!("配置已上传至服务器（{bytes} 字节，{when}）"),
                    );
                }
                Event::ConfigDownloaded {
                    updated_at,
                    device_name,
                    settings,
                } => {
                    self.settings.apply_syncable(settings);
                    capture::set_color_grade(self.settings.color_grade.into());
                    capture::set_encode_perf(self.settings.encode_perf.into());
                    let json = self.settings.to_json();
                    crate::settings::RecordSettings::save_json(&json);
                    self.saved_settings = json;
                    let when = account::date_of(&updated_at).unwrap_or(updated_at);
                    let from = if device_name.trim().is_empty() {
                        String::new()
                    } else {
                        format!("，来源设备：{device_name}")
                    };
                    self.toast_icon(
                        icon::CLOUD_ARROW_DOWN,
                        format!("已拉取并应用云端配置（更新于 {when}{from}）"),
                    );
                }
                Event::Error(err) => {
                    self.toast_error(err);
                }
            }
        }
    }

    pub(crate) fn open_plans(&mut self, _ctx: &egui::Context) {}

    pub(crate) fn plans_dialog(&mut self, _ctx: &egui::Context) {}

    /// Settings' Account pane: self-hosted login/register and cross-PC config sync.
    pub(crate) fn account_group(&mut self, ui: &mut egui::Ui, f: &crate::settings_ui::Filter) {
        if !f.shows(ACCOUNT_WORDS) {
            return;
        }
        let ctx = ui.ctx().clone();
        let p = theme::pal(ui);

        let Some(session) = self.account.session.clone() else {
            // Signed out: server URL, username, password, Login & Register.
            let busy = self.account.busy;
            ui_kit::card(ui, "account_out", |ui| {
                ui.add_space(4.0);
                ui.label(theme::text("自建账号与配置漫游", 17.0, W::Semibold).color(p.text));
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        theme::text(
                            "登录或注册你的私有账号后，可将录制参数、快捷键与画质配置上传到服务器并在其他电脑一键同步；同时你的唯一用户凭证将作为夸克网盘备份目录名称。",
                            13.0,
                            W::Regular,
                        )
                        .color(p.text2),
                    )
                    .wrap(),
                );
                ui.add_space(14.0);

                ui.label(theme::text("用户名", 12.5, W::Medium).color(p.text2));
                ui.add_space(4.0);
                ui.add_sized(
                    [ui.available_width().min(420.0), 32.0],
                    egui::TextEdit::singleline(&mut self.account.ui_username)
                        .hint_text("3~32 位字母、数字、下划线或短横线"),
                );
                ui.add_space(10.0);

                ui.label(theme::text("密码", 12.5, W::Medium).color(p.text2));
                ui.add_space(4.0);
                let mut submit_enter = false;
                ui.horizontal(|ui| {
                    let w = (ui.available_width() - 72.0).clamp(160.0, 348.0);
                    let pass_resp = ui.add_sized(
                        [w, 32.0],
                        egui::TextEdit::singleline(&mut self.account.ui_password)
                            .password(!self.account.ui_show_password)
                            .hint_text("至少 6 位密码（回车登录）"),
                    );
                    if pass_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        submit_enter = true;
                    }
                    let toggle = if self.account.ui_show_password { "隐藏" } else { "显示" };
                    if Btn::ghost(toggle).small().show(ui).clicked() {
                        self.account.ui_show_password = !self.account.ui_show_password;
                    }
                });
                ui.add_space(8.0);

                egui::CollapsingHeader::new(theme::text("自定义服务器地址", 12.0, W::Medium).color(p.text3))
                    .default_open(false)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let w = (ui.available_width() - 90.0).clamp(180.0, 340.0);
                            ui.add_sized(
                                [w, 30.0],
                                egui::TextEdit::singleline(&mut self.settings.account_server_url)
                                    .hint_text("http://8.148.78.12/hasteclip"),
                            );
                            if Btn::ghost("恢复默认").small().show(ui).clicked() {
                                self.settings.account_server_url = crate::settings::RecordSettings::default().account_server_url;
                            }
                        });
                    });
                ui.add_space(10.0);

                let can_submit = !busy
                    && !self.settings.account_server_url.trim().is_empty()
                    && !self.account.ui_username.trim().is_empty()
                    && !self.account.ui_password.is_empty();

                if submit_enter && can_submit {
                    let url = self.settings.account_server_url.clone();
                    let user = self.account.ui_username.clone();
                    let pass = self.account.ui_password.clone();
                    self.account.ui_prompt_sync = true;
                    self.account.login(&ctx, &url, &user, &pass);
                }

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if Btn::primary("登录")
                        .enabled(can_submit)
                        .tip("使用已有账号登录服务器")
                        .show(ui)
                        .clicked()
                    {
                        let url = self.settings.account_server_url.clone();
                        let user = self.account.ui_username.clone();
                        let pass = self.account.ui_password.clone();
                        self.account.ui_prompt_sync = true;
                        self.account.login(&ctx, &url, &user, &pass);
                    }
                    if Btn::normal("注册账号")
                        .enabled(can_submit)
                        .tip("在服务器注册新账号并生成唯一用户凭证")
                        .show(ui)
                        .clicked()
                    {
                        let url = self.settings.account_server_url.clone();
                        let user = self.account.ui_username.clone();
                        let pass = self.account.ui_password.clone();
                        self.account.register(&ctx, &url, &user, &pass);
                    }
                    if busy {
                        ui.spinner();
                        ui.label(theme::text("正在连接服务器…", 12.5, W::Regular).color(p.text3));
                    }
                });
                ui.add_space(4.0);
            });
            return;
        };

        let me = self.account.me.clone();
        let busy = self.account.busy;

        // Who is signed in.
        ui_kit::card(ui, "account_who", |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                let (tile, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
                ui.painter().rect_filled(tile, 8.0, p.control);
                let letter = session
                    .username
                    .chars()
                    .next()
                    .map(|c| c.to_uppercase().to_string())
                    .unwrap_or_else(|| "U".to_owned());
                ui.painter().text(
                    tile.center(),
                    egui::Align2::CENTER_CENTER,
                    letter,
                    theme::font(17.0, W::Semibold),
                    p.text,
                );
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add_space(2.0);
                    ui.label(theme::text(&session.username, 15.0, W::Semibold).color(p.text));
                    let status = if self.account.offline {
                        format!("用户凭证：{}  ·  暂时无法连接服务器", session.user_id)
                    } else {
                        format!("用户凭证：{}  ·  {}", session.user_id, session.server_url)
                    };
                    ui.label(theme::text(status, 12.5, W::Regular).color(p.text3));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if Btn::ghost("退出登录").small().show(ui).clicked() {
                        self.account.sign_out();
                        self.toast_icon(icon::SIGN_OUT, "已退出登录，云端配置与夸克网盘文件仍会保留");
                    }
                    if Btn::ghost("用户中心")
                        .small()
                        .tip("在浏览器中打开服务端用户中心页面")
                        .show(ui)
                        .clicked()
                    {
                        account::open(&ctx, format!("{}/account", session.server_url));
                    }
                    if Btn::ghost("刷新状态")
                        .small()
                        .enabled(!busy)
                        .show(ui)
                        .clicked()
                    {
                        self.account.refresh_me(&ctx);
                    }
                });
            });
        });

        // Cross-PC Config Sync card.
        ui_kit::section_head(ui, "配置云同步", false, |_| {});
        ui_kit::card(ui, "account_sync", |ui| {
            ui.add_space(2.0);
            let sync_note = match me.as_ref() {
                Some(m) if m.has_config => {
                    let when = m
                        .config_updated_at
                        .as_deref()
                        .and_then(account::date_of)
                        .unwrap_or_else(|| "未知时间".to_owned());
                    format!("云端已有备份配置（上次更新：{when}）。")
                }
                Some(_) => "云端暂无备份配置，你可以上传当前电脑的设置作为云端模板。".to_owned(),
                None => "点击“刷新状态”可检查云端配置时间，或直接上传/拉取配置。".to_owned(),
            };
            ui.label(theme::text("跨设备参数漫游", 15.0, W::Semibold).color(p.text));
            ui.add_space(4.0);
            ui.add(egui::Label::new(theme::text(sync_note, 13.0, W::Regular).color(p.text2)).wrap());
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(
                    theme::text(
                        "同步范围：帧率、码率、编码器与高性能模式、实时调色、快捷键、主题与更新设置等。本地录制路径、显示器、麦克风及摄像头硬件选择会保留在本机，不会被覆盖。",
                        12.5,
                        W::Regular,
                    )
                    .color(p.text3),
                )
                .wrap(),
            );
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if Btn::primary("上传当前配置")
                    .enabled(!busy)
                    .tip("将本机可漫游设置打包为 JSON 上传至服务器")
                    .show(ui)
                    .clicked()
                {
                    let syncable = self.settings.to_syncable();
                    self.account
                        .upload_config(&ctx, env!("CARGO_PKG_VERSION"), syncable);
                }
                if Btn::normal("拉取云端配置并应用")
                    .enabled(!busy)
                    .tip("从服务器下载配置并立即应用到本机")
                    .show(ui)
                    .clicked()
                {
                    self.account.download_config(&ctx);
                }
                if busy {
                    ui.spinner();
                }
            });
            ui.add_space(2.0);
        });
    }
}
