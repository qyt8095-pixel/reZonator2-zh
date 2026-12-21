//! Numeric expressions only. No embedded Python, imports or file access.
use super::{unit_scale, value, Result};
use crate::Matrix;
use serde_json::Value;
use std::collections::BTreeMap;

type Vars = BTreeMap<String, f64>;
fn eval(text: &str, vars: &Vars) -> Result<f64> {
    if text.len() > 2048 || !text.is_ascii() || text.contains("print") {
        return Err("不支持该表达式".into());
    }
    let x = fasteval::ez_eval(text, &mut vars.clone())
        .map_err(|e| format!("公式 {text} 计算失败 ({e})"))?;
    if !x.is_finite() {
        return Err("公式结果不是有限数".into());
    }
    Ok(x)
}

// Global calculations use SI. Links copy the result into the target's unit.
pub(super) fn resolve(doc: &mut Value) -> Result<()> {
    let mut vars = Vars::new();
    let mut pending = doc["formulas"].as_array().cloned().unwrap_or_default();
    if let Some(custom) = doc["custom_params"].as_object() {
        for (name, p) in custom {
            if !pending.iter().any(|f| f["target_param"] == *name) {
                vars.insert(name.clone(), value(p, "value")?);
            }
        }
    }
    while !pending.is_empty() {
        let idx = pending
            .iter()
            .position(|f| {
                f["param_deps"].as_array().is_some_and(|deps| {
                    deps.iter()
                        .all(|dep| dep.as_str().is_some_and(|s| vars.contains_key(s)))
                })
            })
            .ok_or("全局公式有循环依赖或缺少参数")?;
        let f = pending.remove(idx);
        let key = f["target_param"].as_str().ok_or("缺少公式目标")?;
        let x = eval(f["code"].as_str().ok_or("缺少公式")?, &vars)?;
        let scale = unit_scale(&doc["custom_params"][key])?;
        doc["custom_params"][key]["value"] = (x / scale).into();
        vars.insert(key.into(), x);
    }
    if let Some(links) = doc["param_links"].as_array().cloned() {
        for link in links {
            let name = link["source_param"].as_str().ok_or("无效的全局参数名")?;
            let x = vars
                .get(name)
                .ok_or_else(|| format!("未定义全局参数 {name}"))?;
            let i = link["target_elem"].as_u64().ok_or("缺少关联元件")? as usize;
            let k = link["target_param"].as_str().ok_or("缺少关联参数")?;
            let scale = unit_scale(&doc["elements"][i]["params"][k])?;
            doc["elements"][i]["params"][k]["value"] = (x / scale).into();
        }
    }
    Ok(())
}

// Accept only a declarative subset of legacy calc_matrix functions. In
// particular, reject branches or additional statements instead of ignoring them.
pub(super) fn matrix(e: &Value, t: bool) -> Result<Matrix> {
    let unsupported = "不支持该 ElemFormula 脚本";
    let code = e["formula"].as_str().ok_or(unsupported)?.trim();
    let code = if let Some(rest) = code.strip_prefix("'''") {
        rest.split_once("'''").ok_or(unsupported)?.1
    } else {
        code
    };
    let mut lines = code
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'));
    let mut vars = Vars::new();
    loop {
        let line = lines.next().ok_or(unsupported)?;
        if line.starts_with("def calc_matrix(") && line.ends_with(':') {
            break;
        }
        if !line.starts_with("from math import ") && !line.starts_with("from rezonator import ") {
            return Err(unsupported.into());
        }
    }
    loop {
        let line = lines.next().ok_or(unsupported)?;
        if line == "return {" {
            break;
        }
        let (alias, rhs) = line.split_once('=').ok_or(unsupported)?;
        let args = rhs
            .trim()
            .strip_prefix("elem.param(")
            .and_then(|s| s.strip_suffix(')'))
            .ok_or(unsupported)?;
        let (name, default) = args.split_once(',').ok_or(unsupported)?;
        let name = name.trim().trim_matches(['\'', '"']);
        let x = if e["params"][name].is_null() {
            eval(default, &vars)?
        } else {
            value(&e["params"][name], "value")?
        };
        vars.insert(alias.trim().to_string(), x);
    }
    let mut result = None;
    for line in lines.by_ref() {
        if line == "}" {
            if lines.next().is_some() {
                return Err(unsupported.into());
            }
            return result.ok_or(unsupported.into());
        }
        let (key, rhs) = line.split_once(':').ok_or(unsupported)?;
        let args = rhs
            .trim()
            .trim_end_matches(',')
            .strip_prefix("Matrix(")
            .and_then(|s| s.strip_suffix(')'))
            .ok_or(unsupported)?;
        let values = args
            .split(',')
            .map(|s| eval(s.trim(), &vars))
            .collect::<Result<Vec<_>>>()?;
        let [a, b, c, d] = values[..] else {
            return Err(unsupported.into());
        };
        let key = key.trim_matches(['\'', '"']);
        if key == if t { "Mt" } else { "Ms" } {
            result = Some(Matrix::real(a, b, c, d))
        }
    }
    Err(unsupported.into())
}
