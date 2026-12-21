//! Bounded cavity optimization. All input parameters use their displayed units.
mod simplex;
use crate::{
    schema::{calculate, unit_scale},
    study::Sweep,
};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};

const BASES: [usize; 12] = [2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37];
const LIMIT: usize = 50000;
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Constraint {
    Free,
    Length,
    OpticalPath,
}
#[derive(Clone, Debug)]
pub struct Variable {
    pub sweep: Sweep,
    /// When non-empty, enumerate only these values instead of the interval.
    pub choices: Vec<f64>,
}
#[derive(Clone, Debug)]
pub struct Problem {
    pub variables: Vec<Variable>,
    pub constraint: Constraint,
    pub reference: Option<usize>,
    pub target_um: [f64; 2],
    /// T radius, S radius, astigmatism, stability centering.
    pub weights: [f64; 4],
}

#[derive(Clone, Debug)]
pub struct Solution {
    pub values: Vec<f64>,
    pub radii_um: [f64; 2],
    pub merit: f64,
    pub evaluations: usize,
}

fn halton(mut k: usize, base: usize) -> f64 {
    let mut fraction = 1.;
    let mut result = 0.;
    while k > 0 {
        fraction /= base as f64;
        result += fraction * (k % base) as f64;
        k /= base;
    }
    result
}

struct LengthGroup {
    terms: Vec<(usize, f64)>,
    total: f64,
}
impl LengthGroup {
    fn dependent(&self) -> Option<usize> {
        self.terms.last().map(|x| x.0)
    }
    fn enforce(&self, values: &mut [f64], vars: &[Variable]) -> Option<f64> {
        let (&(idx, factor), others) = self.terms.split_last()?;
        let x = (self.total - others.iter().map(|&(i, n)| values[i] * n).sum::<f64>()) / factor;
        let s = &vars[idx].sweep;
        let excess = (x - x.clamp(s.start, s.end)).abs() / (s.end - s.start);
        if excess > 1e-12 {
            return Some(1e4 + 1e5 * excess.powi(2));
        }
        values[idx] = x.clamp(s.start, s.end);
        None
    }
}

impl Problem {
    fn validate(&self, doc: &Value) -> Result<LengthGroup, String> {
        if self.variables.is_empty() || self.variables.len() > BASES.len() {
            return Err("请选择 1 至 12 个变量".into());
        }
        if self.weights.iter().any(|x| !x.is_finite() || *x < 0.)
            || self.weights.iter().all(|&x| x == 0.)
            || self.target_um.iter().any(|&x| !x.is_finite() || x <= 0.)
        {
            return Err("目标半径须为正，至少一个权重须大于零".into());
        }
        if doc["trip_type"] == "SP" && self.weights[3] > 0. {
            return Err("单程系统没有腔稳定性目标".into());
        }
        let mut group = LengthGroup {
            terms: vec![],
            total: 0.,
        };
        let mut work = doc.clone();
        for (i, v) in self.variables.iter().enumerate() {
            let s = &v.sweep;
            let e = &doc["elements"][s.element];
            if e["is_disabled"] == true {
                return Err("请移除已停用元件的变量".into());
            }
            if self.variables[..i]
                .iter()
                .any(|p| p.sweep.element == s.element && p.sweep.key == s.key)
            {
                return Err("变量不能重复".into());
            }
            if v.choices.is_empty() {
                s.check()?
            } else if v.choices.iter().any(|x| !x.is_finite()) {
                return Err("离散候选值无效".into());
            }
            if s.key == "L"
                && if v.choices.is_empty() {
                    s.start < 0.
                } else {
                    v.choices.iter().any(|&x| x < 0.)
                }
            {
                return Err("长度不能为负".into());
            }
            let p = &e["params"][&s.key];
            let x = p["value"].as_f64().ok_or("变量不是数值")?;
            s.set(&mut work, x)?;
            if self.constraint == Constraint::OpticalPath && s.key == "n" {
                return Err("固定光程时不能优化折射率".into());
            }
            if self.constraint != Constraint::Free && s.key == "L" {
                if !v.choices.is_empty() {
                    return Err("固定长度组需要连续的长度变量".into());
                }
                let n = if self.constraint == Constraint::OpticalPath
                    && e["type"] != "ElemEmptyRange"
                {
                    if matches!(
                        e["type"].as_str(),
                        Some("ElemTiltedPlate" | "ElemBrewsterPlate")
                    ) {
                        return Err("斜板厚度不等于光轴长度，不能用于固定光程".into());
                    }
                    e["params"]["n"]["value"].as_f64().ok_or("缺少介质折射率")?
                } else {
                    1.
                };
                if n <= 0. {
                    return Err("折射率须为正".into());
                }
                let factor = n * unit_scale(p)?;
                group.total += x * factor;
                group.terms.push((i, factor));
            }
        }
        if self.constraint != Constraint::Free {
            if group.terms.len() < 2 {
                return Err("固定总长或光程至少需要两个 L 变量".into());
            }
            let bound = |max: bool| {
                group
                    .terms
                    .iter()
                    .map(|&(i, k)| {
                        let s = &self.variables[i].sweep;
                        k * if max { s.end } else { s.start }
                    })
                    .sum::<f64>()
            };
            if group.total < bound(false) - 1e-14 || group.total > bound(true) + 1e-14 {
                return Err("给定范围无法保持当前总长或光程".into());
            }
        }
        Ok(group)
    }

    pub fn apply(&self, doc: &mut Value, values: &[f64]) -> Result<(), String> {
        if values.len() != self.variables.len() {
            return Err("优化结果维度不匹配".into());
        }
        let group = self.validate(doc)?;
        if let Some(i) = group.dependent() {
            let mut checked = values.to_vec();
            if group.enforce(&mut checked, &self.variables).is_some()
                || (checked[i] - values[i]).abs() > 1e-10 * values[i].abs().max(1.)
            {
                return Err("结果与当前长度约束不一致".into());
            }
        }
        let mut next = doc.clone();
        for (var, &x) in self.variables.iter().zip(values) {
            let permitted = if var.choices.is_empty() {
                (var.sweep.start..=var.sweep.end).contains(&x)
            } else {
                var.choices.contains(&x)
            };
            if !permitted {
                return Err("结果超出参数范围".into());
            }
            var.sweep.set(&mut next, x)?
        }
        *doc = next;
        Ok(())
    }

    pub fn solve(&self, doc: &Value, cancel: &AtomicBool) -> Result<Solution, String> {
        let group = self.validate(doc)?;
        let vars = &self.variables;
        let free: Vec<_> = (0..vars.len())
            .filter(|&i| vars[i].choices.is_empty() && group.dependent() != Some(i))
            .collect();
        let branches = vars
            .iter()
            .fold(1usize, |n, v| n.saturating_mul(v.choices.len().max(1)));
        if branches > if free.is_empty() { LIMIT } else { 2048 } {
            return Err("离散组合过多，请减少候选值".into());
        }
        let mut work = doc.clone();
        let mut best = None::<Solution>;
        let mut evaluations = 0;
        let initial: Vec<_> = free
            .iter()
            .map(|&i| {
                let s = &vars[i].sweep;
                let x = doc["elements"][s.element]["params"][&s.key]["value"]
                    .as_f64()
                    .unwrap();
                ((x - s.start) / (s.end - s.start)).clamp(0., 1.)
            })
            .collect();
        let budget = LIMIT / branches;
        for branch in 0..branches {
            let mut values = vec![0.; vars.len()];
            let mut index = branch;
            for (i, var) in vars.iter().enumerate() {
                if !var.choices.is_empty() {
                    values[i] = var.choices[index % var.choices.len()];
                    index /= var.choices.len()
                }
            }
            let stop = evaluations + budget;
            let mut evaluate = |point: &[f64]| -> Option<f64> {
                if cancel.load(Ordering::Relaxed) || evaluations >= stop {
                    return None;
                }
                evaluations += 1;
                for (&i, &t) in free.iter().zip(point) {
                    let s = &vars[i].sweep;
                    values[i] = (s.start + (s.end - s.start) * t).clamp(s.start, s.end);
                }
                if let Some(p) = group.enforce(&mut values, vars) {
                    return Some(p);
                }
                for (v, &x) in vars.iter().zip(&values) {
                    if v.sweep.set(&mut work, x).is_err() {
                        return Some(1e12);
                    }
                }
                let Ok(planes) = calculate(&work, self.reference) else {
                    return Some(1e12);
                };
                let g = planes
                    .each_ref()
                    .map(|a| a.matrix.stability(false).re.abs());
                if planes[0].resonator && g.iter().any(|&x| x >= 1.) {
                    return Some(
                        1e4 + 1e5 * g.iter().map(|x| (x - 1.).max(0.).powi(2)).sum::<f64>(),
                    );
                }
                let radii = planes.map(|p| p.beam.radius.abs() * 1e6);
                if radii.iter().any(|x| !x.is_finite()) {
                    return Some(1e12);
                }
                let residuals = [
                    radii[0] / self.target_um[0] - 1.,
                    radii[1] / self.target_um[1] - 1.,
                    (radii[0] - radii[1]) / radii[0].max(radii[1]).max(1e-12),
                    g[0].hypot(g[1]),
                ];
                let merit = self
                    .weights
                    .iter()
                    .zip(residuals)
                    .map(|(w, r)| w * r * r)
                    .sum::<f64>();
                if !merit.is_finite() {
                    return Some(1e12);
                }
                if best.as_ref().is_none_or(|b| merit < b.merit) {
                    best = Some(Solution {
                        values: values.clone(),
                        radii_um: radii,
                        merit,
                        evaluations,
                    });
                }
                Some(merit)
            };
            if free.is_empty() {
                evaluate(&[]);
            } else {
                let screen = (budget / 4).min(128 * free.len());
                let mut seeds = vec![];
                for k in 0..screen {
                    let x = if k == 0 {
                        initial.clone()
                    } else {
                        (0..free.len()).map(|j| halton(k, BASES[j])).collect()
                    };
                    let Some(score) = evaluate(&x) else { break };
                    seeds.push((score, x));
                }
                seeds.sort_by(|a, b| a.0.total_cmp(&b.0));
                let mut starts: Vec<Vec<f64>> = vec![];
                for (_, point) in seeds {
                    if starts.iter().all(|s| {
                        s.iter()
                            .zip(&point)
                            .map(|(x, y)| (x - y).powi(2))
                            .sum::<f64>()
                            > 0.08 * 0.08
                    }) {
                        starts.push(point);
                        if starts.len() == 3 {
                            break;
                        }
                    }
                }
                for x in &starts {
                    simplex::refine(x, (budget - screen) / starts.len(), &mut evaluate)
                }
            }
            if cancel.load(Ordering::Relaxed) {
                return Err("已取消优化，光路未修改".into());
            }
        }
        let mut solution = best.ok_or("未找到满足约束的稳定解，请调整范围或候选值")?;
        solution.evaluations = evaluations;
        Ok(solution)
    }
}
