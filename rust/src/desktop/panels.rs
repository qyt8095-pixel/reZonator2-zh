use super::*;
use egui::{pos2, Align2, FontId, Rect, Stroke};

fn name(e: &Value) -> &str {
    CATALOG
        .iter()
        .find(|(kind, _, _)| e["type"] == *kind)
        .map(|x| x.1)
        .unwrap_or("公式元件")
}
fn edit_value(ui: &mut Ui, key: &str, p: &mut Value, field: &str, locked: bool) {
    ui.horizontal(|ui| {
        ui.add_sized([65., 23.], egui::Label::new(key));
        if let Some(mut x) = p[field].as_f64() {
            let speed = (x.abs() * 0.002).max(0.001);
            if ui
                .add_enabled(
                    !locked,
                    egui::DragValue::new(&mut x).speed(speed).max_decimals(8),
                )
                .changed()
            {
                p[field] = x.into();
                if field == "value" {
                    p["expr"] = "".into();
                    p["error"] = "".into();
                }
            }
        } else {
            ui.label(p[field].as_str().unwrap_or("—"));
        }
        let unit = p["unit"].as_str().unwrap_or("");
        if unit != "none" {
            ui.colored_label(MUTED, unit);
        }
        if locked {
            ui.colored_label(TEAL, "关联");
        }
    });
}
pub(super) fn card() -> egui::Frame {
    egui::Frame::new()
        .fill(Color32::WHITE)
        .corner_radius(9)
        .inner_margin(14)
        .stroke(Stroke::new(1_f32, Color32::from_rgb(222, 230, 239)))
}
impl Studio {
    pub(super) fn header(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("header")
            .frame(egui::Frame::new().fill(NAVY).inner_margin(12))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.set_height(34.);
                    ui.label(
                        RichText::new("reZonator")
                            .size(23.)
                            .strong()
                            .color(Color32::WHITE),
                    );
                    ui.add_space(12.);
                    ui.menu_button("新建", |ui| {
                        for (i, (title, _)) in PRESETS.iter().enumerate() {
                            if ui.button(*title).clicked() {
                                self.pending = Some(Pending::New(i));
                                ui.close_menu();
                            }
                        }
                    });
                    if ui.button("打开").clicked() {
                        self.choose(FileAction::Open)
                    }
                    if ui.button("另存为").clicked() {
                        self.choose(FileAction::Save)
                    }
                    if ui
                        .add_enabled(self.path.is_some(), egui::Button::new("保存"))
                        .clicked()
                    {
                        if let Some(p) = self.path.clone() {
                            self.save(p)
                        }
                    }
                    ui.add_space(8.);
                    if ui
                        .add_enabled(!self.undo.is_empty(), egui::Button::new("撤销"))
                        .clicked()
                    {
                        self.history(false)
                    }
                    if ui
                        .add_enabled(!self.redo.is_empty(), egui::Button::new("重做"))
                        .clicked()
                    {
                        self.history(true)
                    }
                    if ui.button("多参数优化").clicked() {
                        self.optimizer = Some(optimize::Editor::new(self));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("光路设置").clicked() {
                            self.show_settings = true;
                        }
                        let title = self
                            .path
                            .as_deref()
                            .and_then(|p| p.file_name())
                            .and_then(|s| s.to_str())
                            .or(self.doc["title"].as_str())
                            .unwrap_or("未命名");
                        ui.add(
                            egui::Label::new(RichText::new(title).color(Color32::WHITE)).truncate(),
                        );
                    });
                });
            });
    }
    pub(super) fn settings(&mut self, ctx: &egui::Context) {
        egui::Window::new("光路设置")
            .open(&mut self.show_settings)
            .vscroll(true)
            .default_width(420.)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("名称");
                    let mut title = self.doc["title"].as_str().unwrap_or("").to_string();
                    if ui.text_edit_singleline(&mut title).changed() {
                        self.doc["title"] = title.into()
                    }
                });
                ui.horizontal(|ui| {
                    for (code, title) in [("SW", "驻波腔"), ("RR", "环形腔"), ("SP", "单程系统")]
                    {
                        if ui
                            .selectable_label(self.doc["trip_type"] == code, title)
                            .clicked()
                        {
                            self.doc["trip_type"] = code.into();
                            if code == "SP"
                                && !self.doc["pumps"]
                                    .as_array()
                                    .is_some_and(|p| p.iter().any(|p| p["is_active"] == true))
                            {
                                project::add_pump(&mut self.doc, "Waist");
                            }
                            self.refresh = true;
                        }
                    }
                });
                edit_value(
                    ui,
                    "波长",
                    &mut self.doc["builtin_params"]["lambda"],
                    "value",
                    false,
                );
                ui.separator();
                ui.strong("全局参数");
                let names = self.doc["custom_params"]
                    .as_object()
                    .map(|m| m.keys().cloned().collect::<Vec<_>>())
                    .unwrap_or_default();
                for key in names {
                    let locked = self.doc["formulas"]
                        .as_array()
                        .is_some_and(|f| f.iter().any(|f| f["target_param"] == key));
                    edit_value(
                        ui,
                        &key,
                        &mut self.doc["custom_params"][&key],
                        "value",
                        locked,
                    );
                }
                if self.doc["trip_type"] == "SP" {
                    ui.separator();
                    ui.menu_button("添加泵浦", |ui| {
                        for (mode, title) in project::PUMPS {
                            if ui.button(*title).clicked() {
                                project::add_pump(&mut self.doc, mode);
                                ui.close_menu();
                            }
                        }
                    });
                    let mut active = None;
                    if let Some(pumps) = self.doc["pumps"].as_array_mut() {
                        for (i, pump) in pumps.iter_mut().enumerate() {
                            let selected = pump["is_active"] == true;
                            if ui
                                .radio(
                                    selected,
                                    format!(
                                        "{}   {}",
                                        pump["label"].as_str().unwrap_or(""),
                                        pump["mode"].as_str().unwrap_or("")
                                    ),
                                )
                                .clicked()
                            {
                                active = Some(i)
                            }
                            if selected {
                                if let Some(params) = pump["params"].as_object_mut() {
                                    for (k, p) in params {
                                        edit_value(ui, &format!("{k}   T"), p, "value_t", false);
                                        edit_value(ui, &format!("{k}   S"), p, "value_s", false);
                                    }
                                }
                            }
                        }
                        if let Some(a) = active {
                            for (i, p) in pumps.iter_mut().enumerate() {
                                p["is_active"] = (i == a).into()
                            }
                        }
                    }
                }
            });
    }
    pub(super) fn sidebar(&mut self, ui: &mut Ui) {
        ui.add_space(9.);
        let mode = match self.doc["trip_type"].as_str() {
            Some("SP") => "单程系统",
            Some("RR") => "环形谐振腔",
            _ => "驻波谐振腔",
        };
        ui.heading(mode);
        let wl = &self.doc["builtin_params"]["lambda"];
        ui.colored_label(
            MUTED,
            format!("λ  {} {}", wl["value"], wl["unit"].as_str().unwrap_or("")),
        );
        ui.separator();
        let n = self.doc["elements"].as_array().map_or(0, Vec::len);
        let mut edit = None;
        ui.horizontal(|ui| {
            ui.strong(format!("光学元件   {n}"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.menu_button("＋ 插入", |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(360.)
                        .show(ui, |ui| {
                            for (i, (_, name, _)) in CATALOG.iter().enumerate() {
                                if ui.button(*name).clicked() {
                                    let mut id = n + 1;
                                    while self.doc["elements"].as_array().is_some_and(|v| {
                                        v.iter().any(|e| e["label"] == format!("E{id}"))
                                    }) {
                                        id += 1
                                    }
                                    edit =
                                        Some(Edit::Insert(project::element(i, &format!("E{id}"))));
                                    ui.close_menu();
                                }
                            }
                        });
                });
            });
        });
        for i in 0..n {
            let e = &self.doc["elements"][i];
            let label = format!(
                "{:02}     {:7}     {}{}",
                i + 1,
                e["label"].as_str().unwrap_or(""),
                name(e),
                if e["is_disabled"] == true {
                    "  停用"
                } else {
                    ""
                }
            );
            if ui
                .add_sized(
                    [ui.available_width(), 30.],
                    egui::SelectableLabel::new(i == self.selected, label),
                )
                .clicked()
            {
                self.select(i)
            }
        }
        if n == 0 {
            return;
        }
        let i = self.selected.min(n - 1);
        ui.horizontal(|ui| {
            if ui.add_enabled(i > 0, egui::Button::new("上移")).clicked() {
                edit = Some(Edit::Move(i - 1))
            }
            if ui
                .add_enabled(i + 1 < n, egui::Button::new("下移"))
                .clicked()
            {
                edit = Some(Edit::Move(i + 1))
            }
            if ui.add_enabled(n > 1, egui::Button::new("删除")).clicked() {
                edit = Some(Edit::Delete)
            }
        });
        if let Some(action) = edit {
            if let Some(idx) = project::edit(&mut self.doc, i, action) {
                self.select(idx);
                self.notice = "已更新光路和元件索引".into();
            }
            return;
        }
        ui.separator();
        ui.strong("元件参数");
        let mut enabled = self.doc["elements"][i]["is_disabled"] != true;
        let mut label = self.doc["elements"][i]["label"]
            .as_str()
            .unwrap_or("")
            .to_string();
        ui.horizontal(|ui| {
            if ui.checkbox(&mut enabled, "启用").changed() {
                self.doc["elements"][i]["is_disabled"] = (!enabled).into()
            }
            if ui
                .add(egui::TextEdit::singleline(&mut label).desired_width(115.))
                .changed()
            {
                self.doc["elements"][i]["label"] = label.into()
            }
        });
        let keys = self.doc["elements"][i]["params"]
            .as_object()
            .map(|o| o.keys().cloned().collect::<Vec<_>>())
            .unwrap_or_default();
        for k in keys {
            if k == "n" && self.doc["elements"][i]["type"] == "ElemEmptyRange" {
                continue;
            }
            let locked = project::linked(&self.doc, i, &k);
            edit_value(
                ui,
                &k,
                &mut self.doc["elements"][i]["params"][&k],
                "value",
                locked,
            );
            if locked && ui.small_button("编辑关联的全局参数").clicked() {
                self.show_settings = true;
            }
        }
        ui.add_space(6.);
        ui.colored_label(MUTED, "拖动数值调整，单击可直接输入。");
    }
    pub(super) fn diagram(&mut self, ui: &mut Ui) {
        card().show(ui, |ui| {
            ui.strong("光路布局");
            let n = self.doc["elements"].as_array().map_or(0, Vec::len);
            egui::ScrollArea::horizontal()
                .id_salt("layout")
                .show(ui, |ui| {
                    let w = ui.available_width().max(n as f32 * 82.);
                    let (r, resp) = ui.allocate_exact_size(vec2(w, 84.), egui::Sense::click());
                    let p = ui.painter();
                    let y = r.top() + 34.;
                    let dx = w / n.max(1) as f32;
                    p.line_segment(
                        [pos2(r.left() + 12., y), pos2(r.right() - 12., y)],
                        Stroke::new(1.6_f32, TEAL),
                    );
                    for i in 0..n {
                        let e = &self.doc["elements"][i];
                        let x = r.left() + dx * (i as f32 + 0.5);
                        let color = if e["is_disabled"] == true {
                            Color32::LIGHT_GRAY
                        } else if i == self.selected {
                            TEAL
                        } else {
                            NAVY
                        };
                        let kind = e["type"].as_str().unwrap_or("");
                        let mid = pos2(x, y);
                        if i == self.selected {
                            p.rect_stroke(
                                Rect::from_center_size(mid, vec2(58., 60.)),
                                7.,
                                Stroke::new(1.4_f32, TEAL),
                                egui::StrokeKind::Inside,
                            );
                        }
                        let line = Stroke::new(2.5_f32, color);
                        if kind.ends_with("Range") {
                            p.line_segment(
                                [pos2(x - 21., y - 9.), pos2(x + 21., y - 9.)],
                                Stroke::new(1_f32, color),
                            );
                            for sign in [-1., 1.] {
                                p.line_segment(
                                    [pos2(x + 21. * sign, y - 13.), pos2(x + 21. * sign, y - 5.)],
                                    line,
                                );
                            }
                        } else if kind.contains("Lens") || kind == "ElemCurveMirror" {
                            let sign = if i == 0 { -1. } else { 1. };
                            for k in [sign, -sign] {
                                let points = (0..=32)
                                    .map(|j| {
                                        let t = j as f32 / 16. - 1.;
                                        pos2(x + k * 8. * (1. - t * t), y + 23. * t)
                                    })
                                    .collect();
                                p.add(egui::Shape::line(points, line));
                                if kind == "ElemCurveMirror" {
                                    break;
                                }
                            }
                        } else if kind == "ElemPoint" {
                            p.circle_filled(mid, 4., color);
                        } else {
                            p.line_segment(
                                [pos2(x, y - 22.), pos2(x, y + 22.)],
                                Stroke::new(4_f32, color),
                            );
                        }
                        p.text(
                            pos2(x, r.bottom() - 9.),
                            Align2::CENTER_CENTER,
                            e["label"].as_str().unwrap_or(""),
                            FontId::proportional(14.),
                            color,
                        );
                    }
                    if let Some(pt) = resp.interact_pointer_pos() {
                        if n > 0 {
                            self.select((((pt.x - r.left()) / dx) as usize).min(n - 1))
                        }
                    }
                });
        });
    }
}
