//! Computations for beam profiles, parameter studies and bounded optimization.
use crate::schema::{calculate, value, Analysis};
use serde_json::Value;

pub type Samples = Vec<[f64; 3]>;
type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Debug)]
pub struct Sweep {
    pub element: usize,
    pub key: String,
    pub start: f64,
    pub end: f64,
}

impl Sweep {
    pub fn new(doc: &Value, element: usize, key: &str) -> Self {
        let x = doc["elements"][element]["params"][key]["value"]
            .as_f64()
            .unwrap_or_default();
        let span = if x == 0. { 1. } else { x.abs() * 0.75 };
        Self {
            element,
            key: key.into(),
            start: x - span,
            end: x + span,
        }
    }
    pub fn set(&self, doc: &mut Value, x: f64) -> Result<()> {
        if !x.is_finite()
            || !doc["elements"][self.element]["params"][&self.key]["value"].is_number()
        {
            return Err("请选择数值参数".into());
        }
        if crate::project::linked(doc, self.element, &self.key) {
            return Err("此参数已与全局参数关联".into());
        }
        let p = &mut doc["elements"][self.element]["params"][&self.key];
        p["value"] = x.into();
        p["expr"] = "".into();
        Ok(())
    }
    fn check(&self) -> Result<()> {
        if !self.start.is_finite() || !self.end.is_finite() || self.start >= self.end {
            return Err("扫描终点必须大于起点".into());
        }
        Ok(())
    }
    pub fn scan(&self, doc: &Value, reference: Option<usize>, stability: bool) -> Result<Samples> {
        self.check()?;
        let mut work = doc.clone();
        let mut rows = vec![];
        for i in 0..=160 {
            let x = self.start + (self.end - self.start) * i as f64 / 160.;
            self.set(&mut work, x)?;
            let [t, s] = calculate(&work, reference)
                .map(|planes| {
                    planes.map(|a| {
                        if stability {
                            a.matrix.stability(false).re
                        } else {
                            a.beam.radius * 1e6
                        }
                    })
                })
                .unwrap_or([f64::NAN; 2]);
            rows.push([x, t, s]);
        }
        if rows.iter().all(|r| !r[1].is_finite() && !r[2].is_finite()) {
            return Err("范围内没有有效结果".into());
        }
        Ok(rows)
    }

    /// Find a coarse minimum, then refine only inside its neighboring interval.
    pub fn optimize(
        &self,
        doc: &Value,
        reference: Option<usize>,
        target_um: f64,
    ) -> Result<(f64, f64)> {
        self.check()?;
        if !target_um.is_finite() || target_um <= 0. {
            return Err("目标半径必须为正".into());
        }
        let mut work = doc.clone();
        self.set(&mut work, self.start)?;
        let mut score = |x: f64| {
            if self.set(&mut work, x).is_err() {
                return f64::INFINITY;
            }
            let Ok([t, s]) = calculate(&work, reference) else {
                return f64::INFINITY;
            };
            let residual = |p: Analysis| {
                if p.resonator && !p.matrix.stable() {
                    return f64::INFINITY;
                }
                p.beam.radius.abs() * 1e6 - target_um
            };
            let error = residual(t).hypot(residual(s)) / 2f64.sqrt();
            if error.is_finite() {
                error
            } else {
                f64::INFINITY
            }
        };
        let step = (self.end - self.start) / 160.;
        let mut best = (self.start, f64::INFINITY);
        for i in 0..=160 {
            let x = self.start + step * i as f64;
            let y = score(x);
            if y < best.1 {
                best = (x, y)
            }
        }
        if !best.1.is_finite() {
            return Err("扫描范围内未找到有效光束".into());
        }
        let mut lo = (best.0 - step).max(self.start);
        let mut hi = (best.0 + step).min(self.end);
        for _ in 0..40 {
            let delta = (hi - lo) / 3.;
            let a = lo + delta;
            let b = hi - delta;
            let (fa, fb) = (score(a), score(b));
            if fa < best.1 {
                best = (a, fa)
            }
            if fb < best.1 {
                best = (b, fb)
            }
            if fa < fb {
                hi = b
            } else {
                lo = a
            }
        }
        Ok(best)
    }
}

/// Sample inside uniform sections only. Keep gaps instead of interpolating
/// through dispersive or focusing elements using free-space equations.
pub fn profile(doc: &Value) -> Result<Samples> {
    let mut x = 0.;
    let mut rows = Vec::new();
    let ray = doc["trip_type"] == "SP"
        && doc["pumps"]
            .as_array()
            .and_then(|v| v.iter().find(|p| p["is_active"] == true))
            .is_some_and(|p| matches!(p["mode"].as_str(), Some("RayVector" | "TwoSections")));
    for (i, e) in doc["elements"]
        .as_array()
        .ok_or("缺少元件")?
        .iter()
        .filter(|e| e["is_disabled"] != true)
        .enumerate()
    {
        if e["params"]["L"].is_null() {
            continue;
        }
        let l = value(&e["params"]["L"], "value")?;
        if !l.is_finite() || l < 0. {
            return Err("无效的区间长度".into());
        }
        if matches!(
            e["type"].as_str(),
            Some("ElemEmptyRange" | "ElemMediumRange")
        ) {
            let [t, s] = calculate(doc, Some(i))?;
            for j in 0..=80 {
                let z = l * j as f64 / 80.;
                let radius = |a: &Analysis| {
                    let b = a.beam;
                    let dz = z - l;
                    if ray {
                        return (b.radius + dz * b.half_angle) * 1e6;
                    }
                    let r2 = b.radius.powi(2) * (1. + 2. * dz / b.curvature)
                        + (dz * b.half_angle).powi(2);
                    r2.sqrt() * 1e6
                };
                rows.push([(x + z) * 1000., radius(&t), radius(&s)]);
            }
        } else {
            rows.push([x * 1000., f64::NAN, f64::NAN]);
        }
        x += l;
    }
    if rows.iter().all(|r| !r[1].is_finite() && !r[2].is_finite()) {
        return Err("没有可绘制的均匀区间，请检查腔稳定性".into());
    }
    Ok(rows)
}

/// Row-major stability map. Bit 0 is tangential stability, bit 1 sagittal.
/// A failed optical calculation is distinct from an unstable resonator.
pub fn stability_map(doc: &Value, x: &Sweep, y: &Sweep, size: usize) -> Result<Vec<Option<u8>>> {
    if x.element == y.element && x.key == y.key {
        return Err("请选择两个不同参数".into());
    }
    if doc["trip_type"] == "SP" || !(2..=256).contains(&size) {
        return Err("无效的稳定性图设置".into());
    }
    x.check()?;
    y.check()?;
    let mut work = doc.clone();
    let mut cells = Vec::with_capacity(size * size);
    let at = |axis: &Sweep, i: usize| {
        axis.start + (axis.end - axis.start) * i as f64 / (size - 1) as f64
    };
    for j in 0..size {
        y.set(&mut work, at(y, j))?;
        for i in 0..size {
            x.set(&mut work, at(x, i))?;
            cells.push(
                calculate(&work, None)
                    .ok()
                    .map(|[t, s]| u8::from(t.matrix.stable()) + 2 * u8::from(s.matrix.stable())),
            );
        }
    }
    if cells.iter().all(Option::is_none) {
        return Err("范围内没有有效结果".into());
    }
    Ok(cells)
}
