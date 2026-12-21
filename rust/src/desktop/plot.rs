use super::*;
use egui_plot::{HLine, Line, LineStyle, Plot};
use panels::card;

fn number(x: f64) -> String {
    if x.is_nan() {
        "—".into()
    } else if x.is_infinite() {
        "∞".into()
    } else {
        format!("{x:.4}")
    }
}
pub(super) fn axis_controls(ui: &mut Ui, id: &str, doc: &Value, axis: &mut Sweep) -> bool {
    let mut changed = false;
    let i = axis.element;
    let label = doc["elements"][i]["label"].as_str().unwrap_or("选择参数");
    egui::ComboBox::from_id_salt(id)
        .selected_text(format!("{} · {}", label, axis.key))
        .show_ui(ui, |ui| {
            for (i, e) in doc["elements"].as_array().unwrap().iter().enumerate() {
                if e["is_disabled"] == true {
                    continue;
                }
                if let Some(fields) = e["params"].as_object() {
                    for (k, p) in fields {
                        if (k == "n" && e["type"] == "ElemEmptyRange")
                            || !p["value"].is_number()
                            || project::linked(doc, i, k)
                        {
                            continue;
                        }
                        let text = format!("{} · {k}", e["label"].as_str().unwrap_or(""));
                        if ui
                            .selectable_label(axis.element == i && axis.key == *k, text)
                            .clicked()
                        {
                            *axis = Sweep::new(doc, i, k);
                            changed = true;
                        }
                    }
                }
            }
        });
    ui.label("范围");
    changed |= ui
        .add(egui::DragValue::new(&mut axis.start).speed(0.1))
        .changed();
    ui.label("至");
    changed |= ui
        .add(egui::DragValue::new(&mut axis.end).speed(0.1))
        .changed();
    ui.label(
        doc["elements"][axis.element]["params"][&axis.key]["unit"]
            .as_str()
            .unwrap_or(""),
    );

    changed
}

impl Studio {
    pub(super) fn results(&self, ui: &mut Ui) {
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            let reference = project::reference(&self.doc, self.selected);
            let Ok(results) = schema::calculate(&self.doc, reference).inspect_err(|e| {
                ui.colored_label(RED, e);
            }) else {
                return;
            };
            let width = ui.available_width();
            egui::Grid::new("metrics")
                .min_col_width(width / 6.7)
                .spacing([12., 7.])
                .show(ui, |ui| {
                    let label = if reference.is_some() {
                        self.doc["elements"][self.selected]["label"]
                            .as_str()
                            .unwrap_or("")
                    } else {
                        "默认参考点"
                    };
                    for text in [
                        label,
                        "半径 / µm",
                        "曲率半径 / m",
                        "半角 / mrad",
                        "稳定参数",
                        "状态",
                    ] {
                        ui.colored_label(MUTED, text);
                    }
                    ui.end_row();
                    for (i, a) in results.iter().enumerate() {
                        let (text, color) = if i == 0 {
                            ("T   子午", TEAL)
                        } else {
                            ("S   弧矢", BLUE)
                        };
                        ui.colored_label(color, RichText::new(text).strong());
                        ui.monospace(number(a.beam.radius * 1e6));
                        ui.monospace(number(a.beam.curvature));
                        ui.monospace(number(a.beam.half_angle * 1000.));
                        if a.resonator {
                            ui.monospace(number(a.matrix.stability(false).re));
                            if a.matrix.stable() {
                                ui.colored_label(TEAL, "稳定");
                            } else {
                                ui.colored_label(RED, "不稳定");
                            }
                        } else {
                            ui.label("—");
                            ui.label("单程");
                        }
                        ui.end_row();
                    }
                });
            ui.collapsing("ABCD 矩阵", |ui| {
                for (label, p) in ["T", "S"].iter().zip(results) {
                    let m = p.matrix;
                    ui.label(format!(
                        "{label}   A={:.5}   B={:.5}   C={:.5}   D={:.5}",
                        m.a, m.b, m.c, m.d
                    ));
                }
            });
        });
    }

    fn controls(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            self.refresh |= axis_controls(ui, "x", &self.doc, &mut self.sweep);
            if self.tab == Tab::Radius {
                ui.label("目标 / µm");
                ui.add(egui::DragValue::new(&mut self.target).speed(1.));
                if ui.button("优化并应用").clicked() {
                    let r = project::reference(&self.doc, self.selected);
                    match self.sweep.optimize(&self.doc, r, self.target) {
                        Ok((x, err)) => {
                            if self.sweep.set(&mut self.doc, x).is_ok() {
                                self.notice = format!(
                                    "{} = {x:.6}   ·   双平面均方根误差 {err:.4} µm",
                                    self.sweep.key
                                );
                                self.refresh = true;
                            }
                        }
                        Err(e) => self.notice = e,
                    }
                }
            }
        });
    }
    fn unit(&self) -> &str {
        self.doc["elements"][self.sweep.element]["params"][&self.sweep.key]["unit"]
            .as_str()
            .filter(|u| *u != "none")
            .unwrap_or("")
    }
    pub(super) fn chart(&mut self, ui: &mut Ui) {
        if self.doc["trip_type"] == "SP" && matches!(self.tab, Tab::Stability | Tab::Map) {
            self.tab = Tab::Profile;
            self.refresh = true
        }
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                for (tab, label) in [
                    (Tab::Profile, "光束传播"),
                    (Tab::Stability, "稳定性图"),
                    (Tab::Map, "二维稳定区"),
                    (Tab::Radius, "扫描与优化"),
                    (Tab::Table, "逐元件数据"),
                ] {
                    if matches!(tab, Tab::Stability | Tab::Map) && self.doc["trip_type"] == "SP" {
                        continue;
                    }
                    if ui.selectable_value(&mut self.tab, tab, label).changed() {
                        self.refresh = true
                    }
                }
                ui.colored_label(TEAL, "●  T");
                ui.colored_label(BLUE, "●  S");
                if !matches!(self.tab, Tab::Table | Tab::Map) && ui.button("导出 CSV").clicked() {
                    self.choose(FileAction::Export)
                }
            });
            if self.tab == Tab::Map {
                self.stability_map(ui);
                return;
            }
            if self.tab == Tab::Table {
                egui::ScrollArea::both().id_salt("table").show(ui, |ui| {
                    egui::Grid::new("data")
                        .striped(true)
                        .spacing([16., 8.])
                        .show(ui, |ui| {
                            for h in [
                                "元件",
                                "T / µm",
                                "S / µm",
                                "Rₜ / m",
                                "Rₛ / m",
                                "θT / mrad",
                                "θS / mrad",
                            ] {
                                ui.strong(h);
                            }
                            ui.end_row();
                            for (i, e) in self.doc["elements"]
                                .as_array()
                                .unwrap()
                                .iter()
                                .filter(|e| e["is_disabled"] != true)
                                .enumerate()
                            {
                                ui.label(e["label"].as_str().unwrap_or(""));
                                match schema::calculate(&self.doc, Some(i)) {
                                    Ok([t, s]) => {
                                        for v in [
                                            t.beam.radius * 1e6,
                                            s.beam.radius * 1e6,
                                            t.beam.curvature,
                                            s.beam.curvature,
                                            t.beam.half_angle * 1000.,
                                            s.beam.half_angle * 1000.,
                                        ] {
                                            ui.monospace(number(v));
                                        }
                                    }
                                    Err(e) => {
                                        ui.colored_label(RED, e);
                                    }
                                }
                                ui.end_row();
                            }
                        });
                });
                return;
            }
            if self.tab != Tab::Profile {
                self.controls(ui)
            }
            let stable = self.tab == Tab::Stability;
            let reset = self.refresh;
            if reset {
                self.refresh = false;
                self.rows = if self.tab == Tab::Profile {
                    study::profile(&self.doc)
                } else {
                    self.sweep.scan(
                        &self.doc,
                        project::reference(&self.doc, self.selected),
                        stable,
                    )
                };
            }
            match &self.rows {
                Err(e) => {
                    ui.colored_label(RED, e);
                }
                Ok(rows) => {
                    let x = if self.tab == Tab::Profile {
                        "轴向位置 / mm".to_owned()
                    } else {
                        format!("{}  {}", self.sweep.key, self.unit())
                    };
                    let mut chart = Plot::new("study")
                        .height((ui.available_height() - 10.).max(108.))
                        .x_axis_label(x)
                        .y_axis_label(if stable { "g" } else { "光束半径 / µm" })
                        .allow_scroll(false);
                    if reset {
                        chart = chart.reset()
                    }
                    chart.show(ui, |p| {
                        if stable {
                            for y in [-1., 1.] {
                                p.hline(
                                    HLine::new("稳定边界", y)
                                        .color(RED)
                                        .style(LineStyle::dashed_dense()),
                                );
                            }
                        }
                        for (i, label, color) in [(1, "T", TEAL), (2, "S", BLUE)] {
                            for segment in
                                rows.split(|r| !r[i].is_finite()).filter(|s| !s.is_empty())
                            {
                                let points: Vec<[f64; 2]> =
                                    segment.iter().map(|r| [r[0], r[i]]).collect();
                                let line = Line::new(label, points).color(color).width(if i == 1 {
                                    2.8
                                } else {
                                    1.8_f32
                                });
                                p.line(if i == 1 {
                                    line
                                } else {
                                    line.style(LineStyle::dashed_dense())
                                });
                            }
                        }
                    });
                }
            }
        });
    }
    pub(super) fn export(&mut self, path: PathBuf) {
        let Ok(rows) = &self.rows else {
            self.notice = "无可导出的数据".into();
            return;
        };
        let x = if self.tab == Tab::Profile {
            "z_mm".into()
        } else {
            format!("{}_{}", self.sweep.key, self.unit())
        };
        let y = if self.tab == Tab::Stability {
            "g"
        } else {
            "radius_um"
        };
        let mut csv = format!("{x},T_{y},S_{y}\n");
        for [x, t, s] in rows {
            csv.push_str(&format!("{x},{t},{s}\n"));
        }
        self.notice = match project::save(&path, csv.as_bytes()) {
            Ok(()) => format!("已导出 · {}", path.display()),
            Err(e) => e.to_string(),
        };
    }
}

impl Studio {
    fn stability_map(&mut self, ui: &mut Ui) {
        const N: usize = 64;
        ui.horizontal_wrapped(|ui| {
            ui.strong("X");
            self.refresh |= axis_controls(ui, "map-x", &self.doc, &mut self.sweep);
            ui.colored_label(TEAL, "双向稳定");
            ui.colored_label(BLUE, "仅 T");
            ui.colored_label(Color32::from_rgb(192, 110, 25), "仅 S");
        });
        ui.horizontal_wrapped(|ui| {
            ui.strong("Y");
            self.refresh |= axis_controls(ui, "map-y", &self.doc, &mut self.vertical);
            ui.colored_label(MUTED, "灰色为不稳定，红色为计算失败");
        });
        if self.refresh {
            self.map = study::stability_map(&self.doc, &self.sweep, &self.vertical, N);
            self.refresh = false;
        }
        let cells = match &self.map {
            Ok(c) => c,
            Err(e) => {
                ui.colored_label(RED, e);
                return;
            }
        };
        let (r, resp) = ui.allocate_exact_size(
            vec2(ui.available_width(), (ui.available_height() - 10.).max(96.)),
            egui::Sense::hover(),
        );
        let p = ui.painter();
        let inner = r.shrink2(vec2(46., 18.));
        let delta = inner.size() / N as f32;
        for (i, c) in cells.iter().enumerate() {
            let color = match c {
                Some(3) => TEAL,
                Some(1) => BLUE,
                Some(2) => Color32::from_rgb(235, 160, 60),
                Some(_) => Color32::from_rgb(229, 234, 242),
                None => RED,
            };
            let point =
                inner.min + vec2((i % N) as f32 * delta.x, (N - 1 - i / N) as f32 * delta.y);
            p.rect_filled(
                egui::Rect::from_min_size(point, delta + vec2(0.4, 0.4)),
                0.,
                color,
            );
        }
        let at = |s: &Sweep, t: f32| s.start + (s.end - s.start) * t as f64;
        for j in 0..=4 {
            let t = j as f32 / 4.;
            let font = egui::FontId::monospace(12.);
            p.text(
                egui::pos2(inner.left() + t * inner.width(), inner.bottom() + 13.),
                egui::Align2::CENTER_CENTER,
                format!("{:.2}", at(&self.sweep, t)),
                font.clone(),
                MUTED,
            );
            p.text(
                egui::pos2(inner.left() - 5., inner.bottom() - t * inner.height()),
                egui::Align2::RIGHT_CENTER,
                format!("{:.2}", at(&self.vertical, t)),
                font,
                MUTED,
            );
        }
        if let Some(pos) = resp.hover_pos().filter(|p| inner.contains(*p)) {
            let t = (pos - inner.min) / inner.size();
            resp.on_hover_text(format!(
                "X = {:.4}    Y = {:.4}",
                at(&self.sweep, t.x),
                at(&self.vertical, 1. - t.y)
            ));
        }
    }
}
