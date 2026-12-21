use rezonator::{
    project::{self, Edit},
    schema,
    study::{profile, Sweep},
};
use serde_json::{json, Value};

#[test]
fn global_formula_links_use_si_and_track_edits() {
    let mut d = schema::parse(include_str!("../../bin/examples/global_params.rez")).unwrap();
    d["custom_params"]["F0"]["value"] = 12.into();
    schema::resolve(&mut d).unwrap();
    assert_eq!(d["custom_params"]["dL"]["value"], 6.);
    for link in d["param_links"].as_array().unwrap() {
        let i = link["target_elem"].as_u64().unwrap() as usize;
        let key = link["target_param"].as_str().unwrap();
        assert!(project::linked(&d, i, key));
    }
    d["formulas"][0]["param_deps"] = json!(["dL"]);
    assert!(schema::resolve(&mut d).is_err());
}

#[test]
fn legacy_formula_matches_thin_lens_without_python() {
    let mut doc = schema::parse(include_str!("../../bin/examples/lens_vs_formula.rez")).unwrap();
    let a = schema::calculate(&doc, None).unwrap();
    for e in doc["elements"].as_array_mut().unwrap() {
        if matches!(e["type"].as_str(), Some("ElemThinLens" | "ElemFormula")) {
            e["is_disabled"] = Value::Bool(e["is_disabled"] != true);
        }
    }
    let b = schema::calculate(&doc, None).unwrap();
    for (p, q) in a.into_iter().zip(b) {
        assert!((p.matrix.c - q.matrix.c).norm() < 1e-12);
        assert!((p.matrix.b - q.matrix.b).norm() < 1e-12);
    }
    let e = &mut doc["elements"][3];
    e["is_disabled"] = false.into();
    e["formula"] = "import os\nprint('ignored')".into();
    assert!(schema::calculate(&doc, None).is_err());
}

#[test]
fn editing_remaps_links_and_preserves_unknown_fields() {
    let mut d = project::preset(0);
    d["windows"] = json!([{"args":[{"element_index":2}],"memo":"ok"}]);
    d["notes"] = "保留中文数据".into();
    d["extra"] = json!({"next_version":42});
    project::edit(&mut d, 0, Edit::Insert(project::element(2, "M3"))).unwrap();
    assert!(project::linked(&d, 3, "R"));
    assert_eq!(d["windows"][0]["args"][0]["element_index"], 3);
    project::edit(&mut d, 3, Edit::Move(1)).unwrap();
    assert!(project::linked(&d, 1, "R"));
    project::edit(&mut d, 0, Edit::Delete).unwrap();
    assert!(project::linked(&d, 0, "R"));
    assert_eq!(d["param_links"].as_array().unwrap().len(), 1);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("示例.rez");
    project::save(&path, b"old").unwrap();
    project::save(&path, &serde_json::to_vec(&d).unwrap()).unwrap();
    let saved = schema::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(saved, d);
}

#[test]
fn symmetric_profile_and_optimization() {
    let d = project::preset(0);
    let curve = profile(&d).unwrap();
    assert_eq!(curve.len(), 81);
    assert!((curve[0][1] - curve[80][1]).abs() < 1e-10);
    assert!(curve[40][1] < curve[0][1]);
    let sweep = Sweep::new(&d, 1, "L");
    let scan = sweep.scan(&d, None, true).unwrap();
    assert_eq!(scan.len(), 161);
    assert!((scan[80][1] + 0.28).abs() < 1e-12);
    let (x, err) = sweep.optimize(&d, None, 100.).unwrap();
    assert!((20.0..=140.0).contains(&x) && err < 1e-6);
    assert_eq!(d["elements"][1]["params"]["L"]["value"], 80);
    let linked = Sweep::new(&d, 0, "R");
    assert!(linked.scan(&d, None, true).is_err());
}

#[test]
fn all_insertable_elements_have_valid_defaults() {
    for (i, (kind, _, _)) in project::CATALOG.iter().enumerate() {
        let mut doc = project::preset(2);
        project::edit(&mut doc, 0, Edit::Insert(project::element(i, "E"))).unwrap();
        let result = schema::calculate(&doc, None).unwrap_or_else(|err| panic!("{kind}: {err}"));
        for p in result {
            assert!(p.matrix.det().is_finite())
        }
    }
}

#[test]
fn malformed_files_are_rejected() {
    for bad in ["null", "{}", "{\"elements\":[null]}"] {
        assert!(schema::parse(bad).is_err())
    }
}

#[test]
fn map_matches_stability_at_grid_point() {
    let d = project::preset(0);
    let x = Sweep::new(&d, 1, "L");
    let y = Sweep::new(&d, 0, "Alpha");
    let grid = rezonator::study::stability_map(&d, &x, &y, 9).unwrap();
    assert_eq!(grid[4 * 9 + 4], Some(3));
    assert_eq!(grid[4 * 9 + 8], Some(0));
    assert!(rezonator::study::stability_map(&d, &x, &x, 9).is_err());
}

#[test]
fn switching_pumps_keeps_existing_profiles() {
    let mut doc = project::preset(2);
    let before = doc["pumps"].as_array().unwrap().len();
    for (mode, _) in project::PUMPS {
        project::add_pump(&mut doc, mode);
        let outputs = schema::calculate(&doc, None).unwrap();
        for a in outputs {
            assert!(a.beam.radius.is_finite())
        }
    }
    let all = doc["pumps"].as_array().unwrap();
    assert_eq!(all.len(), before + 6);
    assert_eq!(all.iter().filter(|p| p["is_active"] == true).count(), 1);
}
