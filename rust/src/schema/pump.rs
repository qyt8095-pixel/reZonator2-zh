use super::{unit_scale, value, Result};
use crate::{Beam, Complex, Matrix};
use serde_json::Value;
use std::f64::consts::PI;

pub(super) enum Pump {
    Ray(f64, f64),
    Gaussian(Complex, f64),
}
impl Pump {
    pub(super) fn read(doc: &Value, t: bool, lambda: f64) -> Result<Self> {
        let active = doc["pumps"]
            .as_array()
            .and_then(|p| p.iter().find(|x| x["is_active"] == true))
            .ok_or("缺少活动泵浦")?;
        let p = |k: &str| value(&active["params"][k], if t { "value_t" } else { "value_s" });
        match active["mode"].as_str() {
            Some("RayVector") => {
                let angle = p("V")?;
                Ok(Self::Ray(p("y")? + p("z_y")? * angle.tan(), angle))
            }
            Some("TwoSections") => {
                let y = p("y_2")?;
                let z = p("z_y")?;
                if z == 0. {
                    return Err("两截面间距为零".into());
                }
                Ok(Self::Ray(y, ((y - p("y_1")?) / z).atan()))
            }
            Some(mode @ ("Waist" | "Complex" | "InvComplex" | "Front")) => {
                let mi = p("MI")?.abs();
                if mi == 0. {
                    return Err("无效的 M²".into());
                }
                let reciprocal = |q| crate::divide(1.0.into(), q);
                let q = match mode {
                    "Waist" => Complex::new(p("z_w")?, -PI * p("w_0")?.powi(2) / mi / lambda),
                    "Front" => reciprocal(Complex::new(
                        p("R")?.recip(),
                        lambda * mi / PI / p("w")?.powi(2),
                    )),
                    _ => {
                        let mut inv = if mode == "Complex" {
                            reciprocal(Complex::new(p("Re")?, p("Im")?))
                        } else {
                            // Inverse q uses reciprocal units, e.g. 'mm' means 1/mm.
                            let inv_value = |key: &str| -> Result<f64> {
                                Ok(p(key)? / unit_scale(&active["params"][key])?.powi(2))
                            };
                            Complex::new(inv_value("Re")?, inv_value("Im")?)
                        };
                        inv.im *= mi;
                        reciprocal(inv)
                    }
                };
                if !q.is_finite() || q.im == 0. {
                    return Err("无效的高斯泵浦参数".into());
                }
                Ok(Self::Gaussian(q, mi))
            }
            _ => Err(format!("不支持泵浦 {}", active["mode"])),
        }
    }
    pub(super) fn output(&self, m: Matrix, lambda: f64) -> Result<Beam> {
        Ok(match *self {
            Self::Ray(y, v) => {
                if [m.a, m.b, m.c, m.d].iter().any(|x| x.im != 0.) {
                    return Err("几何泵浦不支持复矩阵".into());
                }
                let [radius, half_angle] = m.ray(y, v);
                Beam {
                    radius,
                    half_angle,
                    curvature: radius / half_angle.sin(),
                }
            }
            Self::Gaussian(q, mi) => Beam::gaussian(m.propagate(q), lambda, mi),
        })
    }
}
