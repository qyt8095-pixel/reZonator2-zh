use eframe::egui::{self, vec2, Color32, RichText, Ui};
use egui_file_dialog::FileDialog;
use rezonator::{
    project::{self, Edit, CATALOG, PRESETS},
    schema,
    study::{self, Samples, Sweep},
};
use serde_json::Value;
use std::{fs, path::PathBuf};
mod optimize;
mod panels;
mod plot;

const NAVY: Color32 = Color32::from_rgb(20, 37, 63);
const TEAL: Color32 = Color32::from_rgb(0, 128, 124);
const BLUE: Color32 = Color32::from_rgb(61, 93, 197);
const MUTED: Color32 = Color32::from_rgb(91, 110, 134);
const RED: Color32 = Color32::from_rgb(179, 53, 56);

pub fn run(path: Option<PathBuf>) -> Result<(), String> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1260., 840.])
            .with_min_inner_size([960., 700.]),
        ..Default::default()
    };
    eframe::run_native(
        "reZonator · 光学设计",
        options,
        Box::new(move |cc| {
            let ctx = &cc.egui_ctx;
            ctx.set_visuals(egui::Visuals::light());
            let mut fonts = egui::FontDefinitions::default();
            let mut candidates = vec![
                ("C:/Windows/Fonts/msyh.ttc".to_string(), 0),
                ("/System/Library/Fonts/PingFang.ttc".to_string(), 0),
                (
                    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc".to_string(),
                    2,
                ),
                (
                    "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc".to_string(),
                    0,
                ),
            ];
            if let Ok(custom) = std::env::var("REZONATOR_FONT") {
                candidates.insert(0, (custom, 0))
            }
            for (file, index) in candidates {
                if let Ok(bytes) = fs::read(file) {
                    let mut font = egui::FontData::from_owned(bytes);
                    font.index = index;
                    fonts.font_data.insert("zh".into(), font.into());
                    for family in fonts.families.values_mut() {
                        family.push("zh".into())
                    }
                    break;
                }
            }
            ctx.set_fonts(fonts);
            ctx.style_mut(|style| {
                style.spacing.item_spacing = vec2(8., 8.);
                style.spacing.button_padding = vec2(10., 6.);
                style.visuals.panel_fill = Color32::WHITE;
                style.visuals.override_text_color = Some(NAVY);
                style.visuals.selection.bg_fill = Color32::from_rgb(200, 235, 232);
                style.visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(235, 240, 247);
                for f in style.text_styles.values_mut() {
                    f.size += 1.;
                }
            });
            let mut app = Studio::new();
            if let Some(p) = path {
                app.open(p);
            }
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| e.to_string())
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Profile,
    Stability,
    Map,
    Radius,
    Table,
}
#[derive(Clone, Copy)]
enum FileAction {
    Open,
    Save,
    Export,
}
enum Pending {
    Open(PathBuf),
    New(usize),
    Close,
}
struct Studio {
    doc: Value,
    baseline: Value,
    previous: Value,
    undo: Vec<Value>,
    redo: Vec<Value>,
    path: Option<PathBuf>,
    selected: usize,
    dialog: FileDialog,
    action: FileAction,
    pending: Option<Pending>,
    closing: bool,
    tab: Tab,
    sweep: Sweep,
    vertical: Sweep,
    map: Result<Vec<Option<u8>>, String>,
    target: f64,
    rows: Result<Samples, String>,
    refresh: bool,
    notice: String,
    error: Option<String>,
    show_settings: bool,
    optimizer: Option<optimize::Editor>,
}
fn dialog() -> FileDialog {
    let mut dialog = FileDialog::new();
    let l = dialog.labels_mut();
    l.title_select_file = "打开光路".into();
    l.title_save_file = "保存文件".into();
    l.open_button = "打开".into();
    l.save_button = "保存".into();
    l.cancel_button = "取消".into();
    l.cancel = "取消".into();
    l.overwrite = "覆盖".into();
    l.working_directory = "工作目录".into();
    l.heading_places = "位置".into();
    l.heading_devices = "设备".into();
    l.heading_pinned = "收藏".into();
    l.home_dir = "主目录".into();
    l.desktop_dir = "桌面".into();
    l.documents_dir = "文档".into();
    l.downloads_dir = "下载".into();
    l.selected_file = "所选文件".into();
    l.file_name = "文件名".into();
    l.file_filter_all_files = "所有文件".into();
    l.show_hidden = "显示隐藏文件".into();
    l.reload = "刷新".into();
    dialog
}

impl Studio {
    fn new() -> Self {
        let doc = project::preset(0);
        Self {
            baseline: doc.clone(),
            previous: doc.clone(),
            undo: vec![],
            redo: vec![],
            selected: 1,
            sweep: Sweep::new(&doc, 1, "L"),
            vertical: Sweep::new(&doc, 0, "Alpha"),
            map: Ok(Vec::new()),
            doc,
            path: None,
            dialog: dialog(),
            action: FileAction::Open,
            pending: None,
            closing: false,
            tab: Tab::Profile,
            target: 100.,
            rows: Ok(vec![]),
            refresh: true,
            notice: "就绪".into(),
            error: None,
            show_settings: false,
            optimizer: None,
        }
    }
    fn reset(&mut self, doc: Value, path: Option<PathBuf>) {
        self.baseline = doc.clone();
        self.previous = doc.clone();
        self.doc = doc;
        self.path = path;
        self.undo.clear();
        self.redo.clear();
        self.error = None;
        self.tab = Tab::Profile;
        self.notice = "就绪".into();
        self.sweep = Sweep::new(&self.doc, 0, "L");
        self.vertical = Sweep::new(&self.doc, 0, "Alpha");
        let reference = if self.doc["trip_type"] == "SP" {
            self.doc["elements"].as_array().unwrap().len() - 1
        } else {
            0
        };
        self.select(reference);
    }
    fn select(&mut self, i: usize) {
        self.selected = i;
        let params = &self.doc["elements"][i]["params"];
        let key = if params["L"]["value"].is_number() && !project::linked(&self.doc, i, "L") {
            Some("L")
        } else {
            params.as_object().and_then(|p| {
                p.iter()
                    .filter(|(k, v)| v["value"].is_number() && !project::linked(&self.doc, i, k))
                    .max_by_key(|(k, _)| matches!(k.as_str(), "F" | "R"))
                    .map(|(k, _)| k.as_str())
            })
        };
        if let Some(k) = key {
            self.sweep = Sweep::new(&self.doc, i, k)
        }
        for (idx, e) in self.doc["elements"].as_array().unwrap().iter().enumerate() {
            if e["is_disabled"] == true {
                continue;
            }
            if let Some(params) = e["params"].as_object() {
                for (key, p) in params {
                    if !p["value"].is_number() || project::linked(&self.doc, idx, key) {
                        continue;
                    }
                    if !self.doc["elements"][self.sweep.element]["params"][&self.sweep.key]["value"]
                        .is_number()
                    {
                        self.sweep = Sweep::new(&self.doc, idx, key);
                    }
                    if (idx != self.sweep.element || *key != self.sweep.key)
                        && ((self.vertical.element == self.sweep.element
                            && self.vertical.key == self.sweep.key)
                            || !self.doc["elements"][self.vertical.element]["params"]
                                [&self.vertical.key]["value"]
                                .is_number())
                    {
                        self.vertical = Sweep::new(&self.doc, idx, key);
                    }
                }
            }
        }
        self.refresh = true;
    }
    fn open(&mut self, path: PathBuf) {
        match fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|s| schema::parse(&s))
        {
            Ok(doc) => self.reset(doc, Some(path)),
            Err(e) => self.notice = format!("打开失败 · {e}"),
        }
    }
    fn save(&mut self, path: PathBuf) {
        if let Err(err) = schema::resolve(&mut self.doc) {
            self.notice = format!("保存失败 · {err}");
            return;
        }
        let result = serde_json::to_vec_pretty(&self.doc)
            .map_err(|e| e.to_string())
            .and_then(|b| project::save(&path, &b).map_err(|e| e.to_string()));
        match result {
            Ok(()) => {
                self.notice = format!("已保存 · {}", path.display());
                self.path = Some(path);
                self.baseline = self.doc.clone();
            }
            Err(e) => self.notice = format!("保存失败 · {e}"),
        }
    }
    fn choose(&mut self, action: FileAction) {
        self.action = action;
        self.dialog = dialog();
        match action {
            FileAction::Open => self.dialog.pick_file(),
            FileAction::Save | FileAction::Export => {
                let name = if matches!(action, FileAction::Save) {
                    "design.rez"
                } else {
                    "scan.csv"
                };
                self.dialog = std::mem::take(&mut self.dialog).default_file_name(name);
                self.dialog.save_file()
            }
        }
    }
    fn history(&mut self, redo: bool) {
        let (from, to) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if let Some(previous) = from.pop() {
            to.push(std::mem::replace(&mut self.doc, previous));
            self.previous = self.doc.clone();
            self.error = schema::resolve(&mut self.doc).err();
            self.select(0);
        }
    }
    fn changed(&mut self, ctx: &egui::Context) {
        if self.doc == self.previous {
            return;
        }
        self.error = schema::resolve(&mut self.doc).err();
        if !ctx.input(|i| i.pointer.primary_down()) {
            self.undo
                .push(std::mem::replace(&mut self.previous, self.doc.clone()));
            if self.undo.len() > 50 {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
        self.refresh = true;
        if !ctx.input(|i| i.pointer.primary_down()) {
            ctx.request_repaint();
        }
    }
    fn confirm(&mut self, ctx: &egui::Context) {
        if self.pending.is_none() {
            return;
        }
        let mut proceed = self.baseline == self.doc;
        if !proceed {
            egui::Modal::new("unsaved".into()).show(ctx, |ui| {
                ui.heading("光路有未保存的修改");
                ui.label("继续将丢弃修改。可先取消，再另存光路。");
                ui.horizontal(|ui| {
                    if ui.button("取消").clicked() {
                        self.pending = None
                    }
                    if ui.button("放弃修改并继续").clicked() {
                        proceed = true
                    }
                });
            });
        }
        if proceed {
            match self.pending.take() {
                Some(Pending::Open(p)) => self.open(p),
                Some(Pending::New(i)) => self.reset(project::preset(i), None),
                Some(Pending::Close) => {
                    self.closing = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close)
                }
                None => (),
            }
        }
    }
}

impl eframe::App for Studio {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().close_requested())
            && !self.closing
            && self.doc != self.baseline
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.pending = Some(Pending::Close)
        }
        if self.pending.is_none() && !ctx.wants_keyboard_input() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::O)) {
                self.choose(FileAction::Open)
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S)) {
                self.choose(FileAction::Save)
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z)) {
                self.history(false)
            }
        }
        self.header(ctx);
        self.settings(ctx);
        self.optimizer(ctx);
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.colored_label(
                    MUTED,
                    if self.doc == self.baseline {
                        "已同步"
                    } else {
                        "未保存"
                    },
                );
                ui.separator();
                if let Some(err) = &self.error {
                    ui.colored_label(RED, err);
                } else {
                    ui.label(&self.notice);
                }
            });
        });
        egui::SidePanel::left("elements")
            .exact_width(276.)
            .resizable(false)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| self.sidebar(ui));
            });
        self.changed(ctx);
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(242, 246, 250))
                    .inner_margin(16),
            )
            .show(ctx, |ui| {
                self.diagram(ui);
                self.results(ui);
                self.chart(ui);
            });
        self.dialog.update(ctx);
        if let Some(path) = self.dialog.take_picked() {
            match self.action {
                FileAction::Open => self.pending = Some(Pending::Open(path)),
                FileAction::Save => self.save(path),
                FileAction::Export => self.export(path),
            }
        }
        self.confirm(ctx);
    }
}
