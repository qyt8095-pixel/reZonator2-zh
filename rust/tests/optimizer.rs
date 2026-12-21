use rezonator::{
    optimizer::{Constraint, Problem, Variable},
    project::{self, Edit},
    schema,
    study::Sweep,
};
use serde_json::json;
use std::sync::atomic::AtomicBool;

fn variable(i: usize, key: &str, lo: f64, hi: f64) -> Variable {
    Variable {
        sweep: Sweep {
            element: i,
            key: key.to_owned(),
            start: lo,
            end: hi,
        },
        choices: vec![],
    }
}
fn problem(vars: Vec<Variable>) -> Problem {
    Problem {
        variables: vars,
        constraint: Constraint::Free,
        reference: None,
        target_um: [100.; 2],
        weights: [1., 1., 0., 0.],
    }
}

#[test]
fn stability_center_has_closed_form() {
    let doc = project::preset(0);
    let mut p = problem(vec![variable(1, "L", 60., 99.)]);
    p.weights = [0., 0., 0., 1.];
    let s = p.solve(&doc, &AtomicBool::new(false)).unwrap();
    // g = 2(1 - L/R)^2 - 1, R = 50 mm.
    assert!((s.values[0] - 50. * (1. + 1. / 2f64.sqrt())).abs() < 1e-4);
    assert!(s.merit < 1e-10);
    assert_eq!(doc["elements"][1]["params"]["L"]["value"], 80);
}

#[test]
fn independent_radii_and_discrete_choices() {
    let mut doc = project::preset(0);
    doc["param_links"] = json!([]);
    let mut target = doc.clone();
    target["elements"][0]["params"]["Alpha"]["value"] = 12.into();
    target["elements"][1]["params"]["L"]["value"] = 70.into();
    let radii = schema::calculate(&target, None)
        .unwrap()
        .map(|a| a.beam.radius * 1e6);
    let mut p = problem(vec![
        variable(0, "Alpha", 4., 22.),
        variable(1, "L", 60., 85.),
    ]);
    p.target_um = radii;
    let flag = AtomicBool::new(false);
    let a = p.solve(&doc, &flag).unwrap();
    assert!(a.merit < 1e-9, "{a:?}");
    p.variables[0].choices = vec![5., 12., 18.];
    let b = p.solve(&doc, &flag).unwrap();
    assert_eq!(b.values[0], 12.);
    assert!((b.values[1] - 70.).abs() < 1e-4);
    assert!(b.evaluations <= 50000);
    p.apply(&mut doc, &b.values).unwrap();
    let got = schema::calculate(&doc, None).unwrap();
    assert!((got[0].beam.radius * 1e6 - radii[0]).abs() < 1e-3);
    p.variables[1].choices = vec![60., 70., 80.];
    let c = p.solve(&doc, &flag).unwrap();
    assert_eq!(c.values, [12., 70.]);
    assert_eq!(c.evaluations, 9);
}

#[test]
fn length_and_optical_constraints_respect_units() {
    let mut d = project::preset(0);
    d["elements"][1]["params"]["L"]["value"] = 35.into();
    let mut range = project::element(12, "medium");
    range["params"]["L"] = json!({"unit":"cm","value":4.5});
    range["params"]["n"]["value"] = 1.5.into();
    project::edit(&mut d, 1, Edit::Insert(range)).unwrap();
    let mut p = problem(vec![variable(1, "L", 20., 48.), variable(2, "L", 3., 6.)]);
    for (constraint, n) in [(Constraint::Length, 1.), (Constraint::OpticalPath, 1.5)] {
        p.constraint = constraint;
        let s = p.solve(&d, &AtomicBool::new(false)).unwrap();
        assert!((s.values[0] + 10. * n * s.values[1] - (35. + 45. * n)).abs() < 1e-9);
        assert!((3.0..=6.).contains(&s.values[1]));
    }
    p.variables[1].sweep.end = 3.2;
    p.variables[0].sweep.end = 22.;
    assert!(p.solve(&d, &AtomicBool::new(false)).is_err());
}

#[test]
fn reject_unstable_duplicate_and_cancelled_runs() {
    let d = project::preset(0);
    let flag = AtomicBool::new(false);
    let mut p = problem(vec![variable(1, "L", 101., 190.)]);
    assert!(p.solve(&d, &flag).unwrap_err().contains("稳定解"));
    p.variables[0] = variable(1, "L", 60., 80.);
    assert!(p
        .solve(&d, &AtomicBool::new(true))
        .unwrap_err()
        .contains("取消"));
    p.variables.push(p.variables[0].clone());
    assert!(p.solve(&d, &flag).unwrap_err().contains("重复"));
    let mut work = d.clone();
    assert!(p.apply(&mut work, &[70., f64::NAN]).is_err());
    assert_eq!(work, d);
}

#[test]
fn incompatible_candidate_is_not_applied() {
    let mut d = project::preset(0);
    let mut p = problem(vec![variable(1, "L", 60., 90.)]);
    let original = d.clone();
    assert!(p.apply(&mut d, &[100.]).is_err());
    p.variables[0].choices = vec![70., 80.];
    assert!(p.apply(&mut d, &[75.]).is_err());
    assert_eq!(d, original);
}
