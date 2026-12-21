//! Read .rez snapshots. No Python or Lua runtime is invoked.
mod elements;
mod formula;
mod pump;
use crate::{trip::Trip, Beam, Matrix};
use elements::element;
use pump::Pump;
use serde_json::Value;
use std::f64::consts::PI;

type Result<T> = std::result::Result<T, String>;

#[derive(Debug)]
pub struct Analysis {
    pub matrix: Matrix,
    pub beam: Beam,
    pub resonator: bool,
}

pub(crate) fn value(param: &Value, key: &str) -> Result<f64> {
    if let Some(err) = param["error"].as_str().filter(|s| !s.is_empty()) {
        return Err(err.into());
    }
    let x = match param[key].as_str() {
        Some("inf") => f64::INFINITY,
        Some("-inf") => f64::NEG_INFINITY,
        _ => param[key].as_f64().ok_or("缺少参数值")?,
    };
    Ok(x * unit_scale(param)?)
}

pub(crate) fn unit_scale(param: &Value) -> Result<f64> {
    let scale = match param["unit"].as_str().ok_or("缺少单位")? {
        "m" | "rad" | "none" | "inv_m2" | "inv_m3" | "inv_m" => 1.,
        "Ao" => 1e-10,
        "amin" => PI / 10800.,
        "cm" => 1e-2,
        "mm" | "mrad" => 1e-3,
        "mkm" | "µm" | "um" => 1e-6,
        "nm" => 1e-9,
        "deg" => PI / 180.,
        u => return Err(format!("不支持单位 {u}")),
    };
    Ok(scale)
}

fn medium(e: &Value) -> Result<f64> {
    if matches!(
        e["type"].as_str(),
        Some("ElemMediumRange" | "ElemThermoMedium" | "ElemGrinMedium" | "ElemGaussDuctMedium")
    ) {
        let index = value(&e["params"]["n"], "value")?;
        if !index.is_finite() || index <= 0. {
            return Err("折射率必须为正".into());
        }
        return Ok(index);
    }
    Ok(1.)
}

fn output_index(elems: &[&Value], reference: usize, trip: Trip) -> Result<f64> {
    let e = elems[reference];
    let kind = e["type"].as_str().unwrap_or_default();
    if kind.ends_with("Medium")
        || kind.ends_with("Range")
        || kind.ends_with("Plate")
        || kind.ends_with("Crystal")
        || matches!(
            kind,
            "ElemThickLens" | "ElemGrinLens" | "ElemThermoLens" | "ElemGaussDuctSlab"
        )
    {
        return medium(e);
    }
    if reference + 1 < elems.len() {
        return medium(elems[reference + 1]);
    }
    match trip {
        Trip::Standing if reference > 0 => medium(elems[reference - 1]),
        Trip::Ring => medium(elems[0]),
        _ => Ok(1.),
    }
}

fn plane(
    doc: &Value,
    elems: &[&Value],
    trip: Trip,
    reference: usize,
    lambda: f64,
    t: bool,
) -> Result<Analysis> {
    let mut m = Matrix::space(0.);
    let apply =
        |e: &Value, reverse: bool, incident: Option<Beam>, matrix: Matrix| -> Result<Matrix> {
            let a = element(e, t, reverse, lambda, incident)
                .map_err(|err| format!("{} {err}", e["label"]))?;
            let out = if matches!(trip, Trip::SinglePass) {
                a * matrix
            } else {
                matrix * a
            };
            if [out.a, out.b, out.c, out.d].iter().any(|x| !x.is_finite()) {
                return Err(format!("{} 矩阵无效", e["label"]));
            }
            Ok(out)
        };
    let index = output_index(elems, reference, trip)?;
    let beam = match trip {
        Trip::Standing | Trip::Ring => {
            for step in (0..).map_while(|i| trip.step(elems.len(), reference, i)) {
                m = apply(elems[step.index], step.reverse, None, m)?;
            }
            m.beam(lambda, index)
        }
        Trip::SinglePass => {
            let pump = Pump::read(doc, t, lambda)?;
            for (i, e) in elems[..=reference].iter().enumerate() {
                let incident = if matches!(
                    e["type"].as_str(),
                    Some("ElemAxiconLens" | "ElemAxiconMirror")
                ) {
                    let n = if i == 0 { 1. } else { medium(elems[i - 1])? };
                    Some(pump.output(m, lambda / n)?)
                } else {
                    None
                };
                m = apply(e, false, incident, m)?;
            }
            pump.output(m, lambda / index)?
        }
    };
    Ok(Analysis {
        matrix: m,
        beam,
        resonator: !matches!(trip, Trip::SinglePass),
    })
}

/// Use the first active resonator element, or the last single-pass element.
pub fn analyze(input: &str) -> Result<[Analysis; 2]> {
    analyze_at(input, None)
}

/// Return tangential and sagittal results at a zero-based active element.
pub fn analyze_at(input: &str, reference: Option<usize>) -> Result<[Analysis; 2]> {
    let doc = parse(input)?;
    calculate(&doc, reference)
}

pub fn parse(input: &str) -> Result<Value> {
    let mut doc: Value = serde_json::from_str(input.trim_start_matches('\u{feff}'))
        .map_err(|err| err.to_string())?;
    let elems = doc["elements"].as_array().ok_or("缺少元件列表")?;
    if elems.is_empty()
        || elems
            .iter()
            .any(|e| !e["type"].is_string() || !e["params"].is_object())
    {
        return Err("光路缺少有效的元件数据".into());
    }
    if !doc["builtin_params"]["lambda"].is_object()
        || !matches!(doc["trip_type"].as_str(), Some("RR" | "SP" | "SW"))
    {
        return Err("缺少波长或无效的光路类型".into());
    }
    if doc["pumps"]
        .as_array()
        .is_some_and(|v| v.iter().any(|p| !p.is_object()))
    {
        return Err("泵浦数据无效".into());
    }
    // Match SchemaReaderJson: 2.0 used the opposite surface sign, and zero
    // instead of infinity for a planar face.
    if doc["schema_version"] == "2.0" {
        for e in doc["elements"].as_array_mut().ok_or("缺少元件列表")? {
            let keys: &[&str] = match e["type"].as_str() {
                Some("ElemThickLens") => &["R1", "R2"],
                Some("ElemSphericalInterface") => &["R"],
                _ => continue,
            };
            for &key in keys {
                let r = e["params"][key]["value"]
                    .as_f64()
                    .ok_or("无效的 2.0 曲率半径")?;
                e["params"][key]["value"] = if r == 0. {
                    Value::from("inf")
                } else {
                    Value::from(-r)
                };
            }
        }
    }
    if doc["schema_version"] == "2.0" {
        doc["schema_version"] = "2.1".into()
    }
    resolve(&mut doc)?;
    Ok(doc)
}

pub fn resolve(doc: &mut Value) -> Result<()> {
    formula::resolve(doc)
}

pub fn calculate(doc: &Value, reference: Option<usize>) -> Result<[Analysis; 2]> {
    let lambda = value(&doc["builtin_params"]["lambda"], "value")?;
    if !lambda.is_finite() || lambda <= 0. {
        return Err("波长必须为正".into());
    }
    let elems: Vec<_> = doc["elements"]
        .as_array()
        .ok_or("缺少元件列表")?
        .iter()
        .filter(|e| e["is_disabled"] != true)
        .collect();
    if elems.is_empty() {
        return Err("没有活动元件".into());
    }
    let trip = match doc["trip_type"].as_str() {
        Some("SP") => Trip::SinglePass,
        Some("RR") => Trip::Ring,
        Some("SW") if elems.len() > 1 => Trip::Standing,
        Some("SW") => return Err("驻波腔至少需要两个活动元件".into()),
        _ => return Err("未知光路类型".into()),
    };
    let reference = reference.unwrap_or(if matches!(trip, Trip::SinglePass) {
        elems.len() - 1
    } else {
        0
    });
    if reference >= elems.len() {
        return Err("参考元件超出范围".into());
    }
    let calc = |t| plane(doc, &elems, trip, reference, lambda, t);
    Ok([calc(true)?, calc(false)?])
}
