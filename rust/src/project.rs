//! Retain unknown .rez fields when editing. Element indices are zero-based.
use serde_json::{json, Value};
use std::io::Write;
use std::path::Path;

pub const PRESETS: [(&str, &str); 4] = [
    (
        "对称驻波腔",
        include_str!("../../bin/examples/spherical_symm.rez"),
    ),
    ("环形谐振腔", include_str!("../../bin/examples/ring.rez")),
    ("单透镜光路", include_str!("../../bin/examples/singlet.rez")),
    ("V 形折叠腔", include_str!("../../bin/examples/v_empty.rez")),
];

pub fn preset(i: usize) -> Value {
    let mut doc = crate::schema::parse(PRESETS[i].1).expect("bundled template");
    doc["title"] = PRESETS[i].0.into();
    doc["windows"] = json!([]);
    doc
}

pub fn linked(doc: &Value, index: usize, key: &str) -> bool {
    doc["param_links"].as_array().is_some_and(|links| {
        links
            .iter()
            .any(|l| l["target_elem"] == index && l["target_param"] == key)
    })
}

pub fn reference(doc: &Value, selected: usize) -> Option<usize> {
    let elems = doc["elements"].as_array()?;
    if elems.get(selected)?["is_disabled"] == true {
        return None;
    }
    Some(
        elems[..selected]
            .iter()
            .filter(|e| e["is_disabled"] != true)
            .count(),
    )
}

pub const CATALOG: &[(&str, &str, &str)] = &[
    ("ElemEmptyRange", "空气间隔", "L=80mm n=1"),
    ("ElemCurveMirror", "曲面镜", "R=100mm Alpha=0deg"),
    ("ElemFlatMirror", "平面镜", ""),
    ("ElemThinLens", "薄透镜", "F=50mm Alpha=0deg"),
    ("ElemThickLens", "厚透镜", "L=5mm R1=50mm R2=-50mm n=1.5"),
    ("ElemPlate", "平行平板", "L=5mm n=1.5"),
    ("ElemBrewsterPlate", "布儒斯特板", "L=5mm n=1.5"),
    ("ElemTiltedPlate", "倾斜平板", "L=5mm n=1.5 Alpha=10deg"),
    ("ElemBrewsterCrystal", "布儒斯特晶体", "L=5mm n=1.5"),
    ("ElemTiltedCrystal", "倾斜晶体", "L=5mm n=1.5 Alpha=10deg"),
    ("ElemCylinderLensT", "柱面透镜 T", "F=50mm Alpha=0deg"),
    ("ElemCylinderLensS", "柱面透镜 S", "F=50mm Alpha=0deg"),
    ("ElemMediumRange", "介质区间", "L=10mm n=1.5"),
    ("ElemNormalInterface", "垂直界面", "n1=1 n2=1.5"),
    ("ElemSphericalInterface", "球面界面", "n1=1 n2=1.5 R=50mm"),
    ("ElemBrewsterInterface", "布儒斯特界面", "n1=1 n2=1.5"),
    ("ElemTiltedInterface", "倾斜界面", "n1=1 n2=1.5 Alpha=10deg"),
    (
        "ElemGrinLens",
        "梯度透镜",
        "L=10mm n=1.5 n2t=6.8inv_m2 n2s=6.8inv_m2",
    ),
    (
        "ElemGrinMedium",
        "梯度介质",
        "L=10mm n=1.5 n2t=6.8inv_m2 n2s=6.8inv_m2",
    ),
    ("ElemThermoLens", "热透镜", "L=10mm n=1.5 F=100mm"),
    ("ElemThermoMedium", "热介质", "L=10mm n=1.5 F=100mm"),
    (
        "ElemGaussAperture",
        "高斯光阑",
        "alpha2t=10000inv_m2 alpha2s=10000inv_m2",
    ),
    (
        "ElemGaussApertureLens",
        "高斯光阑透镜",
        "Ft=50mm Fs=50mm alpha2t=10000inv_m2 alpha2s=10000inv_m2",
    ),
    (
        "ElemGaussDuctMedium",
        "高斯导管介质",
        "L=10mm n=1.5 n2t=2inv_m2 n2s=2inv_m2 alpha2t=100inv_m3 alpha2s=100inv_m3",
    ),
    (
        "ElemGaussDuctSlab",
        "高斯导管平板",
        "L=10mm n=1.5 n2t=2inv_m2 n2s=2inv_m2 alpha2t=100inv_m3 alpha2s=100inv_m3",
    ),
    ("ElemAxiconLens", "轴锥透镜", "Alpha=0deg Theta=5deg n=1.5"),
    ("ElemAxiconMirror", "轴锥镜", "Alpha=0deg Theta=5deg"),
    ("ElemMatrix1", "自定义矩阵", "A=1 B=0mm C=0inv_m D=1"),
    (
        "ElemMatrix",
        "双平面矩阵",
        "At=1 Bt=0mm Ct=0inv_m Dt=1 As=1 Bs=0mm Cs=0inv_m Ds=1",
    ),
    ("ElemPoint", "参考点", ""),
];

pub fn element(i: usize, label: &str) -> Value {
    let (kind, _, spec) = CATALOG[i];
    let mut params = json!({});
    for part in spec.split_whitespace() {
        let (key, val) = part.split_once('=').unwrap();
        let (x, u) = val.split_at(val.find(char::is_alphabetic).unwrap_or(val.len()));
        params[key] = json!({"value":x.parse::<f64>().unwrap(),"unit":if u.is_empty(){"none"}else{u},"expr":"","error":""});
    }
    json!({"type":kind,"label":label,"params":params,"title":"","is_disabled":false,"layout_show_label":true,"layout_draw_alt":false})
}

pub enum Edit {
    Insert(Value),
    Delete,
    Move(usize),
}
pub fn edit(doc: &mut Value, index: usize, action: Edit) -> Option<usize> {
    let elements = doc["elements"].as_array_mut()?;
    let mut order: Vec<_> = (0..elements.len()).map(Some).collect();
    if index >= elements.len() {
        return None;
    }
    let selected = match action {
        Edit::Insert(e) => {
            elements.insert(index + 1, e);
            order.insert(index + 1, None);
            index + 1
        }
        Edit::Delete if elements.len() > 1 => {
            elements.remove(index);
            order.remove(index);
            index.min(elements.len() - 1)
        }
        Edit::Move(to) if to < elements.len() => {
            let e = elements.remove(index);
            elements.insert(to, e);
            let old = order.remove(index);
            order.insert(to, old);
            to
        }
        _ => return None,
    };
    if let Some(links) = doc["param_links"].as_array_mut() {
        links.retain_mut(|link| {
            let Some(old) = link["target_elem"].as_u64() else {
                return false;
            };
            let Some(new) = order.iter().position(|&i| i == Some(old as usize)) else {
                return false;
            };
            link["target_elem"] = new.into();
            true
        });
    }
    if let Some(windows) = doc.get_mut("windows") {
        remap_window(windows, &order)
    }
    Some(selected)
}

pub fn save(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}

/// Saved windows use absolute element positions, including disabled elements.
fn remap_window(node: &mut Value, order: &[Option<usize>]) {
    match node {
        Value::Object(fields) => {
            for (key, child) in fields {
                if key == "element_index" {
                    if let Some(old) = child.as_u64() {
                        *child = order
                            .iter()
                            .position(|&v| v == Some(old as usize))
                            .map(Value::from)
                            .unwrap_or_else(|| (-1).into());
                    }
                } else {
                    remap_window(child, order)
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                remap_window(item, order)
            }
        }
        _ => (),
    }
}

pub const PUMPS: &[(&str, &str)] = &[
    ("Waist", "束腰"),
    ("Front", "波前"),
    ("RayVector", "光线矢量"),
    ("TwoSections", "两截面"),
    ("Complex", "复光束参数"),
    ("InvComplex", "逆复光束参数"),
];

pub fn add_pump(doc: &mut Value, mode: &str) {
    let fields: &[(&str, f64, &str)] = match mode {
        "Waist" => &[("w_0", 100., "mkm"), ("z_w", 0., "mm"), ("MI", 1., "none")],
        "Front" => &[("w", 0.1, "mm"), ("R", 1., "m"), ("MI", 1., "none")],
        "RayVector" => &[("y", 1., "mm"), ("V", 0., "mrad"), ("z_y", 0., "mm")],
        "TwoSections" => &[("y_1", 1., "mm"), ("y_2", 1.5, "mm"), ("z_y", 100., "mm")],
        "Complex" => &[("Re", 0., "mm"), ("Im", -30., "mm"), ("MI", 1., "none")],
        "InvComplex" => &[("Re", 0., "m"), ("Im", 30., "m"), ("MI", 1., "none")],
        _ => return,
    };
    if !doc["pumps"].is_array() {
        doc["pumps"] = json!([])
    }
    let pumps = doc["pumps"].as_array_mut().unwrap();
    for p in pumps.iter_mut() {
        p["is_active"] = false.into()
    }
    let mut params = json!({});
    for &(key, x, unit) in fields {
        params[key] = json!({"unit":unit,"value_t":x,"value_s":x})
    }
    let label = format!("P{}", pumps.len() + 1);
    pumps.push(json!({"mode":mode,"params":params,"label":label,"title":"","is_active":true,"color":"#00807c"}))
}
