use super::*;
use rezonator::optimizer::{Constraint, Problem, Solution, Variable};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::{channel, Receiver, TryRecvError},
    Arc,
};

type Outcome = Result<Solution, String>;
struct Job {
    cancel: Arc<AtomicBool>,
    results: Receiver<Outcome>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed)
    }
}

pub(super) struct Editor {
    snapshot: Value,
    problem: Problem,
    candidates: Vec<String>,
    job: Option<Job>,
    outcome: Option<Outcome>,
}

impl Editor {
    pub(super) fn new(studio: &Studio) -> Self {
        let mut variables = vec![];
        for s in [&studio.sweep, &studio.vertical] {
            if !studio.doc["elements"][s.element]["params"][&s.key]["value"].is_number()
                || project::linked(&studio.doc, s.element, &s.key)
                || variables
                    .iter()
                    .any(|v: &Variable| v.sweep.element == s.element && v.sweep.key == s.key)
            {
                continue;
            }
            variables.push(Variable {
                sweep: s.clone(),
                choices: vec![],
            });
        }
        let candidates = vec![String::new(); variables.len()];
        let problem = Problem {
            variables,
            constraint: Constraint::Free,
            reference: project::reference(&studio.doc, studio.selected),
            target_um: [studio.target; 2],
            weights: [1., 1., 0., 0.],
        };
        Self {
            snapshot: studio.doc.clone(),
            problem,
            candidates,
            job: None,
            outcome: None,
        }
    }
    fn run(&mut self, ctx: &egui::Context) {
        for (v, text) in self.problem.variables.iter_mut().zip(&self.candidates) {
            let parsed = text
                .split([',', '，', ' ', ';'])
                .filter(|s| !s.trim().is_empty())
                .map(|s| s.trim().parse::<f64>())
                .collect::<Result<Vec<_>, _>>();
            match parsed {
                Ok(values) => v.choices = values,
                Err(_) => {
                    self.outcome = Some(Err("候选值必须是逗号或空格分隔的数字".into()));
                    return;
                }
            }
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let problem = self.problem.clone();
        let doc = self.snapshot.clone();
        let (tx, results) = channel();
        let ctx = ctx.clone();
        self.job = Some(Job { cancel, results });
        self.outcome = None;
        std::thread::spawn(move || {
            let _ = tx.send(problem.solve(&doc, &flag));
            ctx.request_repaint();
        });
    }
    fn poll(&mut self) {
        if let Some(job) = &self.job {
            self.outcome = match job.results.try_recv() {
                Ok(r) => Some(r),
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => Some(Err("优化任务中断".into())),
            };
            self.job = None;
        }
    }
    fn controls(&mut self, ui: &mut Ui) {
        let p = &mut self.problem;
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.strong("优化变量");
            if ui
                .add_enabled(p.variables.len() < 12, egui::Button::new("添加变量"))
                .clicked()
            {
                let mut axis = Sweep::new(&self.snapshot, 0, "L");
                'outer: for (i, e) in self.snapshot["elements"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .enumerate()
                {
                    if e["is_disabled"] == true {
                        continue;
                    }
                    for (key, param) in e["params"].as_object().unwrap() {
                        if key == "n" && e["type"] == "ElemEmptyRange"
                            || !param["value"].is_number()
                            || project::linked(&self.snapshot, i, key)
                            || p.variables
                                .iter()
                                .any(|v| v.sweep.element == i && v.sweep.key == *key)
                        {
                            continue;
                        }
                        axis = Sweep::new(&self.snapshot, i, key);
                        break 'outer;
                    }
                }
                p.variables.push(Variable {
                    sweep: axis,
                    choices: vec![],
                });
                self.candidates.push(String::new());
                changed = true;
            }
        });
        ui.colored_label(
            MUTED,
            "连续变量使用左右边界。输入离散候选值后仅搜索这些数值。",
        );
        let mut remove = None;
        for (i, v) in p.variables.iter_mut().enumerate() {
            ui.push_id(i, |ui| {
                ui.horizontal_wrapped(|ui| {
                    changed |= plot::axis_controls(ui, "variable", &self.snapshot, &mut v.sweep);
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut self.candidates[i])
                                .desired_width(145.)
                                .hint_text("离散值，如 50,75,100"),
                        )
                        .changed();
                    if ui.button("移除").clicked() {
                        remove = Some(i)
                    }
                });
            });
        }
        if let Some(i) = remove {
            p.variables.remove(i);
            self.candidates.remove(i);
            changed = true
        }
        ui.horizontal(|ui| {
            ui.label("长度约束");
            for (mode, title) in [
                (Constraint::Free, "自由"),
                (Constraint::Length, "固定总长"),
                (Constraint::OpticalPath, "固定光程"),
            ] {
                changed |= ui
                    .selectable_value(&mut p.constraint, mode, title)
                    .changed();
            }
        });
        if p.constraint != Constraint::Free {
            ui.colored_label(
                MUTED,
                "保持选中 L 变量的当前总和，最后一个 L 由其他长度推算。光程按 n × L 计算。",
            );
        }
        ui.separator();
        let labels: Vec<_> = self.snapshot["elements"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["is_disabled"] != true)
            .map(|e| e["label"].as_str().unwrap_or(""))
            .collect();
        ui.horizontal(|ui| {
            ui.strong("参考元件");
            egui::ComboBox::from_id_salt("opt-reference")
                .selected_text(
                    p.reference
                        .and_then(|i| labels.get(i))
                        .copied()
                        .unwrap_or("默认"),
                )
                .show_ui(ui, |ui| {
                    for (i, label) in labels.iter().enumerate() {
                        changed |= ui
                            .selectable_value(&mut p.reference, Some(i), *label)
                            .changed()
                    }
                });
        });
        ui.horizontal_wrapped(|ui| {
            for (i, label) in ["T 半径 / µm", "S 半径 / µm"].iter().enumerate() {
                ui.label(*label);
                changed |= ui
                    .add(
                        egui::DragValue::new(&mut p.target_um[i])
                            .speed(0.5)
                            .range(0.001..=1e9),
                    )
                    .changed();
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("权重");
            for (i, label) in ["T", "S", "像散", "稳定中心"].iter().enumerate() {
                if i == 3 && self.snapshot["trip_type"] == "SP" {
                    continue;
                }
                ui.label(*label);
                changed |= ui
                    .add(
                        egui::DragValue::new(&mut p.weights[i])
                            .speed(0.01)
                            .range(0.0..=1e6),
                    )
                    .changed();
            }
        });
        if changed {
            self.outcome = None
        }
    }
}

impl Studio {
    pub(super) fn optimizer(&mut self, ctx: &egui::Context) {
        let Some(mut editor) = self.optimizer.take() else {
            return;
        };
        editor.poll();
        let mut open = true;
        let mut apply = false;
        egui::Window::new("多参数优化")
            .open(&mut open)
            .default_width(660.)
            .default_height(550.)
            .vscroll(true)
            .show(ctx, |ui| {
                if self.doc != editor.snapshot {
                    ui.colored_label(RED, "光路已经改变，旧结果不能应用。");
                    if ui.button("重新读取当前光路").clicked() {
                        editor = Editor::new(self)
                    }
                    return;
                }
                ui.add_enabled_ui(editor.job.is_none(), |ui| editor.controls(ui));
                ui.separator();
                if let Some(job) = &editor.job {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("正在搜索…");
                        if ui.button("取消").clicked() {
                            job.cancel.store(true, Ordering::Relaxed);
                        }
                    });
                } else if ui.button("开始优化").clicked() {
                    editor.run(ctx)
                }
                match &editor.outcome {
                    None => (),
                    Some(Err(e)) => {
                        ui.colored_label(RED, e);
                    }
                    Some(Ok(s)) => {
                        ui.colored_label(
                            TEAL,
                            format!(
                                "T  {:.4} µm      S  {:.4} µm      目标函数 {:.4e}      {} 次计算",
                                s.radii_um[0], s.radii_um[1], s.merit, s.evaluations
                            ),
                        );
                        for (v, x) in editor.problem.variables.iter().zip(&s.values) {
                            let e = &self.doc["elements"][v.sweep.element];
                            let p = &e["params"][&v.sweep.key];
                            ui.label(format!(
                                "{} · {}     {}   →   {:.7}  {}",
                                e["label"].as_str().unwrap_or(""),
                                v.sweep.key,
                                p["value"],
                                x,
                                p["unit"].as_str().unwrap_or("")
                            ));
                        }
                        apply = ui.button("应用到当前光路").clicked();
                    }
                }
            });
        if apply {
            if let Some(Ok(s)) = editor.outcome {
                match editor.problem.apply(&mut self.doc, &s.values) {
                    Ok(()) => {
                        self.notice = "已应用多参数优化结果，可撤销".into();
                        self.refresh = true;
                    }
                    Err(e) => self.notice = e,
                }
            }
        } else if open {
            self.optimizer = Some(editor)
        }
    }
}
