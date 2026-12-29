//! 首次启动配置向导（Quiet Glass · 三步）。
//!
//! 原来的单页长表单把录制目标、存储、音频和性能参数一次放在眼前。
//! 现在按用户做决定的心智顺序拆为三步：记录什么 → 回放多久 → 画质与性能。
//! 所有字段都仍然存在，只是按步骤展示；设置中重新打开时从第 1 步开始。

use crate::settings::{AudioSourceCfg, BufferModeCfg, CaptureTarget, ColorGradeCfg, EncodePerfCfg, Encoder, OutputResolution, ShortcutAction, SourceKind};
use crate::settings_ui::{human_bytes, length_words};
use crate::theme::{self, W, icon};
use crate::ui_kit::{self, Btn, Dismissed as _, Item, Row, Seg};
use crate::App;

/// 向导版本号：当 `settings.setup_shown < ONBOARDING_ROUND` 时在启动时弹出。
pub(crate) const ONBOARDING_ROUND: u32 = 1;

const REPLAY_PRESETS: [u32; 6] = [30, 60, 120, 300, 600, 1200];
const FPS_PRESETS: [u32; 4] = [60, 120, 144, 240];

impl App {
    /// 首次启动向导弹窗（非 macOS；或在设置中手动重新打开）。
    pub(crate) fn onboarding_dialog(&mut self, ctx: &egui::Context) {
        if !self.setup_open {
            return;
        }
        let mut finish = false;
        let mut skip = false;
        let mut next = false;
        let mut previous = false;
        let mut add_sound = false;
        let mut preview_sound = false;
        let idle = self.rec_state.idle();
        let lock = (!idle).then(|| "请先停止当前录制/回放再修改".to_owned());
        let step = self.setup_step.min(2);
        let (step_title, step_subtitle) = match step {
            0 => ("你想先记录什么？", "之后随时可以在「采集源」里添加摄像头、文字或其他画面。"),
            1 => ("回放多长，才刚好？", "缓存一直在内存或磁盘里滚动，按下保存键才会把最近这段留成片段。"),
            _ => ("最后，把清晰和流畅调到你的档位。", "不用懂编码器参数：选好分辨率和帧率，其它保持推荐值就可以开始。"),
        };
        let modal = ui_kit::dialog(ctx, "onboarding_wizard", 590.0, |ui| {
            let p = theme::pal(ui);
            ui.horizontal(|ui| {
                ui.label(theme::text("HASTECLIP  ·  快速配置", 11.5, W::Semibold).color(p.primary));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(theme::text(format!("{}/3", step + 1), 11.5, W::Medium).color(p.text3));
                    ui.add_space(4.0);
                    for i in (0..3).rev() {
                        let color = if i == step { p.primary } else { p.line2 };
                        ui.label(theme::text(if i == step { "━━" } else { "━" }, 12.0, W::Semibold).color(color));
                    }
                });
            });
            ui.add_space(10.0);
            ui.label(theme::text(step_title, 22.0, W::Semibold).color(p.text));
            ui.add_space(4.0);
            ui.add(egui::Label::new(theme::text(step_subtitle, 13.0, W::Regular).color(p.text2)).wrap());
            ui.add_space(14.0);

            egui::ScrollArea::vertical().id_salt(("onboarding_step", step)).max_height(390.0).show(ui, |ui| {
                ui_kit::list(ui, "onboarding_list", |l| {
                    if step == 0 {
                        // 1. 录制项目（整个屏幕 / 游戏和应用）
                        let apps_mode = matches!(self.settings.capture, CaptureTarget::Apps { .. });
                        if capture::app_capture() {
                            let opts = [
                                Seg { icon: None, label: "整个屏幕", tip: Some("捕获显示器上的全部画面") },
                                Seg { icon: None, label: "游戏和应用", tip: Some("仅捕获指定游戏/应用，可在「采集源」中添加具体程序") },
                            ];
                            let (picked, _) = l.row(
                                Row::new("录制项目").note(if apps_mode { "可在「采集源」中添加或切换要录制的游戏窗口" } else { "捕获选定显示器的全部画面" }),
                                |ui| ui_kit::segmented_opts(ui, "ob_capture_kind", &opts, usize::from(apps_mode), None, true),
                            );
                            if let Some(i) = picked {
                                if i == 0 && apps_mode {
                                    let apps = std::mem::replace(&mut self.settings.capture, CaptureTarget::Screen);
                                    if matches!(apps, CaptureTarget::Apps { .. }) {
                                        self.settings.idle_apps = Some(apps);
                                    }
                                } else if i == 1 && !apps_mode {
                                    self.settings.capture = self.settings.idle_apps.take().unwrap_or(CaptureTarget::Apps { apps: Vec::new(), away_screen: true });
                                }
                            }
                        }
                        if !apps_mode && self.screens.len() > 1 {
                            let names: Vec<String> = self.screens.iter().map(|d| d.name.clone()).collect();
                            let at = self.display_at();
                            let mut pick = None;
                            l.row(Row::new("目标显示器").kid(), |ui| {
                                let current = names.get(at).cloned().unwrap_or_else(|| "主显示器".to_owned());
                                let r = ui_kit::select(ui, &current, 180.0);
                                ui_kit::menu_popup(&r, false, 230.0, |ui| {
                                    for (i, name) in names.iter().enumerate() {
                                        if Item::new(name.clone()).check(at == i).show(ui).clicked() {
                                            pick = Some(i);
                                        }
                                    }
                                });
                            });
                            if let Some(i) = pick {
                                self.settings.display_id = Some(self.screens[i].id.clone());
                                self.settings.display_index = i;
                            }
                        }
                        // 2. 保存位置
                        let dir_str = self.settings.output_dir.display().to_string();
                        l.row(Row::new("保存位置").note(dir_str), |ui| {
                            if Btn::normal("更改目录…").small().show(ui).clicked()
                                && let Some(dir) = rfd::FileDialog::new().set_directory(&self.settings.output_dir).pick_folder()
                            {
                                self.settings.output_dir = dir;
                                self.refresh_clips();
                            }
                        });
                        // 3. 保存回放快捷键
                        l.row(Row::new("保存回放快捷键").note("游戏中按下即可保存精彩片段，点击按键可修改"), |ui| {
                            let listening = self.recording_shortcut.as_ref().is_some_and(|(a, _)| *a == ShortcutAction::SaveClip);
                            let keys = crate::shortcuts::keys(&self.settings.shortcuts.save_clip).unwrap_or_default();
                            let tip = if listening { "请按下新快捷键（Esc 取消）" } else { "点击后按下新快捷键" };
                            if ui_kit::keycaps(ui, &keys, listening).on_hover_text(tip).clicked() {
                                self.recording_shortcut = if listening { None } else { Some((ShortcutAction::SaveClip, None)) };
                            }
                            if listening {
                                self.listen_for_shortcut(ui, ShortcutAction::SaveClip);
                            }
                        });
                    }

                    if step == 1 {
                        l.row(
                            Row::new("自动开启即时回放").note("打开软件后自动在后台缓存画面，按下快捷键即可保存精彩片段"),
                            |ui| ui_kit::switch(ui, &mut self.settings.auto_start_buffer),
                        );
                        l.row(Row::new("即时回放时长").note("越长越能留住整段高光，也会用更多内存或磁盘缓存"), |ui| {
                            let current = length_words(self.settings.replay_seconds);
                            let r = ui_kit::select(ui, &current, 150.0);
                            ui_kit::menu_popup(&r, false, 200.0, |ui| {
                                for &secs in &REPLAY_PRESETS {
                                    if Item::new(length_words(secs)).check(self.settings.replay_seconds == secs).show(ui).clicked() {
                                        self.settings.replay_seconds = secs;
                                    }
                                }
                            });
                        });
                        let estimated = self.estimated_bytes(self.settings.replay_seconds as f64);
                        l.row(Row::new("回放缓存位置").note(format!("系统内存约需 {}；推荐：零硬盘损耗、保存极快", human_bytes(estimated))), |ui| {
                            let cur = self.settings.buffer_mode;
                            let r = ui_kit::select(ui, cur.label(), 190.0);
                            ui_kit::menu_popup(&r, false, 210.0, |ui| {
                                for m in BufferModeCfg::ALL {
                                    if Item::new(m.label()).check(cur == m).show(ui).clicked() {
                                        self.settings.buffer_mode = m;
                                    }
                                }
                            });
                        });
                        let sound_on = self.settings.save_sound.enabled;
                        l.row(Row::new("保存片段时播放提示音").note("保存回放片段时是否播放声音提示"), |ui| ui_kit::switch(ui, &mut self.settings.save_sound.enabled));
                        l.well("onboarding_sound", sound_on, |l| {
                            let cfg = &mut self.settings.save_sound;
                            l.row(Row::new("提示音效").kid().note("内置四段原创柔和提示音，也可以加载自己的声音。"), |ui| {
                                let name = crate::sound::BUILTIN
                                    .iter()
                                    .find(|(id, _)| *id == cfg.sound)
                                    .map(|(_, n)| (*n).to_owned())
                                    .or_else(|| cfg.custom.iter().find(|c| crate::sound::id_of(c) == cfg.sound).map(|c| c.name.clone()))
                                    .unwrap_or_else(|| "尚未添加提示音".to_owned());
                                let r = ui_kit::select(ui, &name, 180.0);
                                ui_kit::menu_popup(&r, false, 240.0, |ui| {
                                    for (id, n) in crate::sound::BUILTIN {
                                        if Item::new(n).check(cfg.sound == id).show(ui).clicked() {
                                            cfg.sound = id.to_owned();
                                            preview_sound = true;
                                        }
                                    }
                                    if !cfg.custom.is_empty() {
                                        ui_kit::menu_sep(ui);
                                    }
                                    for c in cfg.custom.iter() {
                                        let id = crate::sound::id_of(c);
                                        if Item::new(c.name.clone()).check(cfg.sound == id).show(ui).clicked() {
                                            cfg.sound = id;
                                            preview_sound = true;
                                        }
                                    }
                                });
                            });
                            l.row(Row::new("试听与加载").kid().note("支持 MP3、WAV、OGG、FLAC 等音频；加载后自动试听一次。"), |ui| {
                                let ready = crate::sound::BUILTIN.iter().any(|(id, _)| *id == cfg.sound)
                                    || cfg.custom.iter().any(|c| crate::sound::id_of(c) == cfg.sound);
                                if Btn::normal("试听").with_icon(icon::PLAY).small().enabled(ready).tip("播放当前提示音").show(ui).clicked() {
                                    preview_sound = true;
                                }
                                if Btn::normal("加载提示音…").with_icon(icon::PLUS).small().tip("从电脑选择一个自定义提示音").show(ui).clicked() {
                                    add_sound = true;
                                }
                            });
                            l.row(Row::new("提示音音量").kid(), |ui| {
                                ui.label(theme::text(format!("{:.0}%", cfg.volume * 100.0), 12.5, W::Regular).color(theme::pal(ui).text2));
                                let r = crate::transport::slider(ui, &mut cfg.volume, 150.0).on_hover_text("松开时试听当前音量");
                                if r.drag_stopped() || (r.changed() && !r.dragged()) {
                                    preview_sound = true;
                                }
                            });
                        });
                        // 桌面音频
                        let mut desktop_on = self.settings.audio_sources.iter().any(|s| matches!(s.kind, SourceKind::Desktop { .. }) && s.enabled);
                        let desktop_before = desktop_on;
                        l.row(Row::new("录制游戏/桌面声音"), |ui| {
                            ui_kit::switch(ui, &mut desktop_on);
                        });
                        if desktop_on != desktop_before {
                            if let Some(src) = self.settings.audio_sources.iter_mut().find(|s| matches!(s.kind, SourceKind::Desktop { .. })) {
                                src.enabled = desktop_on;
                            } else if desktop_on {
                                self.settings.audio_sources.push(AudioSourceCfg::new("桌面音频", SourceKind::Desktop { exclude_apps: true, leave_out: Vec::new() }));
                            }
                        }
                        // 麦克风与设备
                        let mut mic_on = self.settings.audio_sources.iter().any(|s| matches!(s.kind, SourceKind::Microphone { .. }) && s.enabled);
                        let mic_before = mic_on;
                        l.row(Row::new("录制麦克风"), |ui| {
                            ui_kit::switch(ui, &mut mic_on);
                        });
                        if mic_on != mic_before {
                            let mut found = false;
                            for src in self.settings.audio_sources.iter_mut() {
                                if matches!(src.kind, SourceKind::Microphone { .. }) {
                                    src.enabled = mic_on;
                                    found = true;
                                }
                            }
                            if !found && mic_on {
                                self.settings.audio_sources.push(AudioSourceCfg::new("麦克风", SourceKind::Microphone { device: capture::audio::DEFAULT_DEVICE.into() }));
                            }
                        }
                        if mic_on {
                            let inputs = self.audio.inputs.clone();
                            let default_in = self.audio.default_input.clone();
                            if let Some(mic_src) = self.settings.audio_sources.iter_mut().find(|s| matches!(s.kind, SourceKind::Microphone { .. }) && s.enabled)
                                && let SourceKind::Microphone { device } = &mut mic_src.kind
                            {
                                l.row(Row::new("麦克风设备").kid(), |ui| {
                                    let name_of = |id: &str| inputs.iter().find(|d| d.id == id).map(|d| d.name.clone());
                                    let def_label = match default_in.as_deref() {
                                        Some(id) => format!("系统默认（{}）", name_of(id).unwrap_or_else(|| id.to_owned())),
                                        None => "系统默认".to_owned(),
                                    };
                                    let shown = if *device == capture::audio::DEFAULT_DEVICE {
                                        def_label.clone()
                                    } else {
                                        name_of(device).unwrap_or_else(|| format!("{device}（未连接）"))
                                    };
                                    let r = ui_kit::select(ui, &shown, 220.0);
                                    ui_kit::menu_popup(&r, false, 260.0, |ui| {
                                        if Item::new(def_label).check(*device == capture::audio::DEFAULT_DEVICE).show(ui).clicked() {
                                            *device = capture::audio::DEFAULT_DEVICE.into();
                                        }
                                        for d in &inputs {
                                            if Item::new(d.name.clone()).check(*device == d.id).show(ui).clicked() {
                                                *device = d.id.clone();
                                            }
                                        }
                                    });
                                });
                            }
                        }
                    }

                    if step == 2 {
                        l.row(Row::new("回放分辨率").locked(lock.clone()), |ui| {
                            let current = self.settings.resolution.label();
                            let r = ui_kit::select(ui, &current, 150.0);
                            ui_kit::menu_popup(&r, false, 240.0, |ui| {
                                for res in [OutputResolution::Native, OutputResolution::P2160, OutputResolution::P1440, OutputResolution::P1080, OutputResolution::P720] {
                                    if Item::new(res.label()).check(self.settings.resolution == res).value(res.note()).show(ui).clicked() {
                                        self.settings.resolution = res;
                                    }
                                }
                            });
                        });
                        l.row(Row::new("回放帧率").note("游戏优先推荐 60 fps；原生 120 fps 更清晰但更吃编码器").locked(lock.clone()), |ui| {
                            let current = format!("{} fps", self.settings.fps);
                            let r = ui_kit::select(ui, &current, 150.0);
                            ui_kit::menu_popup(&r, false, 180.0, |ui| {
                                for &fps in &FPS_PRESETS {
                                    if Item::new(format!("{fps} fps")).check(self.settings.fps == fps).show(ui).clicked() {
                                        self.settings.fps = fps;
                                    }
                                }
                            });
                        });
                        l.row(
                            Row::new("编码性能模式")
                                .note("120Hz+ 或 AMD 显卡建议选「高性能防丢帧」")
                                .locked(lock.clone()),
                            |ui| {
                                let prev = self.settings.encode_perf;
                                let r = ui_kit::select(ui, self.settings.encode_perf.label(), 210.0);
                                ui_kit::menu_popup(&r, false, 260.0, |ui| {
                                    for m in EncodePerfCfg::ALL {
                                        if Item::new(m.label()).check(self.settings.encode_perf == m).show(ui).clicked() {
                                            self.settings.encode_perf = m;
                                        }
                                    }
                                });
                                if self.settings.encode_perf != prev {
                                    capture::set_encode_perf(self.settings.encode_perf.into());
                                }
                            },
                        );
                        let rec = self.recommended_mbps();
                        let preset = self.settings.video_quality_preset.and_then(crate::settings::QualityPreset::index);
                        let quality_note = format!("{}每分钟约 {}", if preset.is_some() { "" } else { "自定义码率，" }, human_bytes(self.estimated_bytes(60.0)));
                        l.row(Row::new("画质 / 码率").note(quality_note).locked(lock.clone()), |ui| {
                            self.quality_field(ui, rec);
                        });
                        l.row(
                            Row::new("编码器")
                                .note("推荐自动或硬件编码，几乎不占游戏性能")
                                .locked(lock),
                            |ui| {
                                let r = ui_kit::select(ui, self.settings.encoder.label(), 150.0);
                                ui_kit::menu_popup(&r, false, 240.0, |ui| {
                                    for e in [Encoder::Auto, Encoder::Hardware, Encoder::Software] {
                                        if Item::new(e.label()).check(self.settings.encoder == e).show(ui).clicked() {
                                            self.settings.encoder = e;
                                        }
                                    }
                                });
                            },
                        );
                        l.row(Row::new("调色预设").note("可在「采集源 → 调色」中微调更多参数与三色 RGB"), |ui| {
                            let current = ColorGradeCfg::built_in_presets()
                                .iter()
                                .find(|(_, p)| *p == self.settings.color_grade)
                                .map(|(n, _)| *n)
                                .unwrap_or("自定义");
                            let r = ui_kit::select(ui, current, 170.0);
                            ui_kit::menu_popup(&r, false, 210.0, |ui| {
                                for (name, p) in ColorGradeCfg::built_in_presets() {
                                    if Item::new(*name).check(self.settings.color_grade == *p).show(ui).clicked() {
                                        self.settings.color_grade = *p;
                                        capture::set_color_grade(self.settings.color_grade.into());
                                    }
                                }
                            });
                        });
                    }
                });
            });

            ui.add_space(6.0);
            ui.label(theme::text("提示：快捷键、编码格式和单独麦克风音轨等进阶项可在「设置」中继续调整。", 11.5, W::Regular).color(p.text3));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if step > 0 {
                    previous = ui.add(ui_kit::button("上一步", false).ghost()).clicked();
                } else {
                    skip = ui.add(ui_kit::button("稍后设置", false).ghost()).clicked();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if step == 2 {
                        finish = ui.add(ui_kit::button("完成设置", true)).clicked();
                    } else {
                        next = ui.add(ui_kit::button("继续", true)).clicked();
                    }
                    if step > 0 && ui.add(ui_kit::button("稍后设置", false).ghost()).clicked() {
                        skip = true;
                    }
                });
            });
        });

        if next && self.setup_step < 2 {
            self.setup_step += 1;
        }
        if previous {
            self.setup_step = self.setup_step.saturating_sub(1);
        }
        if add_sound {
            let picked = rfd::FileDialog::new()
                .add_filter("Audio", &["mp3", "wav", "ogg", "oga", "opus", "flac", "m4a", "aac", "wma"])
                .pick_file();
            if let Some(path) = picked {
                let cfg = &mut self.settings.save_sound;
                match crate::sound::add_custom(&path, &cfg.custom) {
                    Ok(c) => {
                        cfg.sound = crate::sound::id_of(&c);
                        cfg.enabled = true;
                        cfg.custom.push(c);
                        crate::sound::play(&cfg.sound, cfg.volume, false);
                    }
                    Err(e) => self.toast_error(e),
                }
            }
        }
        if preview_sound && !add_sound {
            let cfg = &self.settings.save_sound;
            if !cfg.sound.is_empty() {
                crate::sound::play(&cfg.sound, cfg.volume, false);
            }
        }
        if finish || skip || modal.dismissed() {
            self.setup_open = false;
            self.settings.setup_shown = ONBOARDING_ROUND;
            if finish {
                self.toast_icon(icon::CHECK, "初始配置已保存，可在「设置」中随时调整");
            }
            if self.settings.auto_start_buffer && self.rec_state.idle() {
                self.start_clipping_at_launch();
            }
        }
    }
}
