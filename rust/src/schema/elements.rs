use super::{value, Result};
use crate::{Beam, Complex, Matrix};
use serde_json::Value;
use std::f64::consts::PI;

fn grin(l: f64, n: f64, n2: f64, lens: bool) -> Matrix {
    let scale = if lens { n } else { 1. };
    if n2 == 0. {
        return Matrix::space(l / scale);
    }
    let g = (n2.abs() / n).sqrt();
    let x = g * l;
    let (s, c) = if n2 > 0. {
        x.sin_cos()
    } else {
        (x.sinh(), x.cosh())
    };
    Matrix::real(c, s / scale / g, -n2.signum() * scale * g * s, c)
}

pub(super) fn element(
    e: &Value,
    t: bool,
    reverse: bool,
    lambda: f64,
    incident: Option<Beam>,
) -> Result<Matrix> {
    let p = |k: &str| value(&e["params"][k], "value").map_err(|err| format!("{k}: {err}"));
    let kind = e["type"].as_str().ok_or("缺少元件类型")?;
    let power = |c: f64| -> Result<Matrix> {
        let cos = p("Alpha")?.cos();
        Ok(Matrix::real(1., 0., if t { c / cos } else { c * cos }, 1.))
    };
    let interface = |a: f64, b: f64, r: f64| Matrix::real(1., 0., (a - b) / r / b, a / b);
    Ok(match kind {
        "ElemFormula" => super::formula::matrix(e, t)?,
        "ElemPoint" | "ElemFlatMirror" => Matrix::space(0.),
        "ElemMediumRange" | "ElemEmptyRange" => Matrix::space(p("L")?),
        "ElemCurveMirror" => power(-2. / p("R")?)?,
        "ElemThinLens" => power(-1. / p("F")?)?,
        "ElemCylinderLensT" | "ElemCylinderLensS" => {
            if t == kind.ends_with('T') {
                power(-1. / p("F")?)?
            } else {
                Matrix::space(0.)
            }
        }
        "ElemAxiconMirror" | "ElemAxiconLens" => {
            let theta = p("Theta")?;
            let angle = if kind.ends_with("Lens") {
                (theta.sin() * p("n")?).asin() - theta
            } else {
                2. * theta
            };
            power(-angle / incident.ok_or("轴锥元件需要单程泵浦")?.radius.abs())?
        }
        "ElemPlate" => Matrix::space(p("L")? / p("n")?),
        "ElemBrewsterPlate" | "ElemBrewsterCrystal" => {
            let n = p("n")?;
            let axis = if kind.ends_with("Plate") {
                p("L")? * n.hypot(1.) / n
            } else {
                p("L")?
            };
            Matrix::space(if t { axis / n.powi(3) } else { axis / n })
        }
        "ElemMatrix1" => Matrix::real(p("A")?, p("B")?, p("C")?, p("D")?),
        "ElemMatrix" if t => Matrix::real(p("At")?, p("Bt")?, p("Ct")?, p("Dt")?),
        "ElemMatrix" => Matrix::real(p("As")?, p("Bs")?, p("Cs")?, p("Ds")?),
        "ElemTiltedCrystal" => {
            let (n, l, a) = (p("n")?, p("L")?, p("Alpha")?);
            Matrix::space(if t {
                l * n * a.cos().powi(2) / (n * n - a.sin().powi(2))
            } else {
                l / n
            })
        }
        "ElemTiltedPlate" => {
            let n2 = p("n")?.powi(2);
            let sin2 = p("Alpha")?.sin().powi(2);
            let s = n2 - sin2;
            Matrix::space(p("L")? / s.sqrt() * if t { n2 * (1. - sin2) / s } else { 1. })
        }
        "ElemTiltedInterface"
        | "ElemNormalInterface"
        | "ElemBrewsterInterface"
        | "ElemSphericalInterface" => {
            let (mut a, mut b) = (p("n1")?, p("n2")?);
            if reverse {
                std::mem::swap(&mut a, &mut b)
            }
            match kind {
                "ElemTiltedInterface" if t => {
                    let angle = p("Alpha")? * if reverse { -1. } else { 1. };
                    let ratio = if angle < 0. {
                        angle.cos() / (angle.sin() * b / a).asin().cos()
                    } else {
                        (angle.sin() * a / b).asin().cos() / angle.cos()
                    };
                    Matrix::real(ratio, 0., 0., a / b / ratio)
                }
                "ElemSphericalInterface" => {
                    interface(a, b, if reverse { -p("R")? } else { p("R")? })
                }
                "ElemBrewsterInterface" if t => Matrix::real(b / a, 0., 0., (a / b).powi(2)),
                _ => Matrix::real(1., 0., 0., a / b),
            }
        }
        "ElemThickLens" => {
            let n = p("n")?;
            let (r1, r2) = if reverse {
                (-p("R2")?, -p("R1")?)
            } else {
                (p("R1")?, p("R2")?)
            };
            interface(n, 1., r2) * Matrix::space(p("L")?) * interface(1., n, r1)
        }
        "ElemGrinLens" | "ElemGrinMedium" | "ElemThermoLens" | "ElemThermoMedium" => {
            let (l, n) = (p("L")?.abs(), p("n")?.abs());
            let n2 = if kind.starts_with("ElemThermo") {
                crate::grin::gradient(l, n, p("F")?).ok_or("热透镜梯度求解失败")?
            } else {
                p(if t { "n2t" } else { "n2s" })?
            };
            grin(l, n, n2, kind.ends_with("Lens"))
        }
        "ElemGaussDuctMedium" | "ElemGaussDuctSlab" => {
            let n = p("n")?;
            let l = p("L")?;
            let scale = if kind.ends_with("Slab") { n } else { 1. };
            let n2 = p(if t { "n2t" } else { "n2s" })?;
            let loss = p(if t { "alpha2t" } else { "alpha2s" })?;
            let g = Complex::new(n2 / n, lambda * loss / n / (2. * PI)).sqrt();
            if g == Complex::default() {
                Matrix::space(l / scale)
            } else {
                let (sin, cos) = ((g * l).sin(), (g * l).cos());
                Matrix {
                    a: cos,
                    b: crate::divide(sin, g) / scale,
                    c: -g * scale * sin,
                    d: cos,
                }
            }
        }
        "ElemGaussAperture" | "ElemGaussApertureLens" => {
            let mut m = Matrix::space(0.);
            m.c.im = -lambda * p(if t { "alpha2t" } else { "alpha2s" })? / (2. * PI);
            if kind.ends_with("Lens") {
                m.c.re = -1. / p(if t { "Ft" } else { "Fs" })?
            }
            m
        }
        _ => return Err(format!("不支持元件 {kind}")),
    })
}
