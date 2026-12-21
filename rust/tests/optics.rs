use rezonator::{schema::analyze, Beam, Complex, Matrix};

fn close(x: f64, expected: f64, tol: f64) {
    assert!((x - expected).abs() < tol, "{x} differs from {expected}");
}

#[test]
fn matrix_and_ray_order() {
    let space = Matrix::space(0.5);
    let lens = Matrix::real(1., 0., -2., 1.);
    assert_eq!((space * lens).ray(1., 0.), [0., -2.]);
    assert_eq!((lens * space).ray(1., 0.), [1., -2.]);
    let q = Complex::new(0.25, -0.1);
    assert!(((space * lens).propagate(q) - space.propagate(lens.propagate(q))).norm() < 1e-14);
    assert_eq!((lens * space).det(), Complex::new(1., 0.));
}

#[test]
fn complex_stability() {
    let mut m = Matrix::space(1.);
    m.a = Complex::i();
    assert!(m.stable());
    assert_eq!(m.stability(true), Complex::new(1., -0.5));
    for sign in [1., -1.] {
        assert!(!Matrix::real(sign, 1., 0., sign).stable());
        assert_eq!(
            Matrix::space(sign).beam(1e-6, 1.).curvature,
            sign * f64::INFINITY
        );
    }
}

// Reference values from src/tests/test_AbcdCalculator.cpp.
#[test]
fn resonator_beams() {
    let t = Matrix::real(1.22740581, 0.933155617, -5.17573851, -3.12021454).beam(1e-6, 1.);
    close(t.radius, 958.984241e-6, 1e-10);
    close(t.curvature, -0.429271897, 1e-9);
    close(t.half_angle, 0.129402667_f64.to_radians(), 1e-10);
    let s = Matrix::real(1.07321435, 0.805228946, -1.57668319, -0.251199535).beam(1e-6, 1.);
    close(s.radius, 530.243033e-6, 1e-10);
    close(s.curvature, -1.21597781, 1e-8);
    close(s.half_angle, 0.0425118626_f64.to_radians(), 1e-10);
    let bad = Matrix::real(-0.577181785, -0.511906815, 24.6309496, 20.1128159).beam(1e-6, 1.);
    assert!(bad.radius.is_nan() && bad.curvature.is_nan() && bad.half_angle.is_nan());
}

// Reference values from src/tests/test_PumpCalculator.cpp.
#[test]
fn gaussian_pump() {
    let q = Complex::new(0.1, -0.0320571);
    let m = Matrix::real(-1.4379022, 0.1681906, -10.1543000, 0.4922850);
    let beam = Beam::gaussian(m.propagate(q), 980e-9, 1.);
    close(beam.radius, 0.0001626936, 1e-10);
    close(beam.curvature, 1.214461, 1e-6);
    close(beam.half_angle, 0.001922044, 1e-9);
    let waist = Beam::gaussian(Complex::new(0., -0.01), 980e-9, 2.);
    assert!(waist.curvature.is_infinite() && waist.half_angle.is_finite());
}

#[test]
fn symmetric_resonator() {
    let [t, s] = analyze(include_str!("../../bin/examples/spherical_symm.rez")).unwrap();
    assert_eq!(t.matrix, s.matrix);
    close(t.matrix.stability(false).re, -0.28, 1e-14);
    close(t.beam.curvature, -0.05, 1e-14);
}

#[test]
fn thick_lens_matches_two_surfaces() {
    let a = analyze(include_str!("../../bin/examples/singlet_thick.rez")).unwrap();
    let b = analyze(include_str!("../../bin/examples/singlet_thick_intf.rez")).unwrap();
    for (x, y) in a.into_iter().zip(b) {
        close(x.matrix.b.re, y.matrix.b.re, 1e-14);
        close(x.beam.radius, y.beam.radius, 1e-14);
        close(x.beam.curvature, y.beam.curvature, 1e-14);
    }
}

#[test]
fn ring_has_two_planes() {
    let [t, s] = analyze(include_str!("../../bin/examples/ring.rez")).unwrap();
    assert!(t.resonator && t.matrix != s.matrix);
    for m in [t.matrix, s.matrix] {
        close(m.det().re, 1., 1e-13);
    }
}

#[test]
fn reject_invalid_input_and_skip_disabled_elements() {
    assert!(analyze("{}").is_err());
    let mut d: serde_json::Value =
        serde_json::from_str(include_str!("../../bin/examples/spherical.rez")).unwrap();
    let e = &mut d["elements"][1];
    e["params"]["L"]["unit"] = "bad".into();
    assert!(analyze(&d.to_string()).unwrap_err().contains("bad"));
    d["elements"][1]["is_disabled"] = true.into();
    assert!(analyze(&d.to_string()).is_ok());
}

#[test]
fn bundled_examples() {
    for entry in std::fs::read_dir("../bin/examples").unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|x| x.to_str()) != Some("rez") {
            continue;
        }
        let result = analyze(&std::fs::read_to_string(&path).unwrap());
        if path.ends_with("lens_vs_formula.rez") {
            assert!(result.unwrap_err().contains("ElemFormula"));
        } else {
            for plane in result.unwrap_or_else(|e| panic!("{}: {e}", path.display())) {
                assert!(plane.matrix.det().is_finite());
            }
        }
    }
}

#[test]
fn grin_reference_values() {
    use rezonator::grin::{focus, gradient};
    close(focus(0.01, 1.73, -68.).unwrap(), -1.4725145128580228, 1e-14);
    close(gradient(0.1, 1.73, 1.45).unwrap(), 6.805876236827568, 1e-12);
    close(
        gradient(1., 1.73, 0.0145).unwrap(),
        36.56807581929833,
        1e-12,
    );
    close(
        gradient(1., 1.73, -0.0145).unwrap(),
        -2749.273150042926,
        1e-12,
    );
    assert_eq!(focus(0.1, 1.73, 0.), Some(f64::INFINITY));
    assert_eq!(gradient(1., 1.73, 0.), None);
}

#[test]
fn round_trip_reference_and_reverse_pass() {
    use rezonator::trip::Trip::*;
    for (trip, reference, expected) in [
        (Standing, 0, vec![0, -1, -2, 3, 2, 1]),
        (Standing, 2, vec![2, 1, 0, -1, -2, 3]),
        (Standing, 3, vec![3, 2, 1, 0, -1, -2]),
        (Ring, 2, vec![2, 1, 0, 3]),
        (SinglePass, 2, vec![2, 1, 0]),
    ] {
        let order: Vec<_> = (0..)
            .map_while(|i| trip.step(4, reference, i))
            .map(|step| step.index as i32 * if step.reverse { -1 } else { 1 })
            .collect();
        assert_eq!(order, expected);
    }
    assert!(Standing.step(0, 0, 0).is_none());
    assert!(Ring.step(2, 2, 0).is_none());
}

#[test]
fn all_pump_modes() {
    let mut doc: serde_json::Value =
        serde_json::from_str(include_str!("../../bin/test_files/test_various_pumps.rez")).unwrap();
    for active in 0..6 {
        for (i, pump) in doc["pumps"].as_array_mut().unwrap().iter_mut().enumerate() {
            pump["is_active"] = (active == i).into();
        }
        let [t, s] = analyze(&doc.to_string()).unwrap();
        assert!(t.beam.radius.is_finite() && s.beam.radius.is_finite());
    }
}

#[test]
fn reference_changes_the_observation_plane() {
    use rezonator::schema::analyze_at;
    let doc = include_str!("../../bin/examples/singlet.rez");
    let [t, s] = analyze_at(doc, Some(0)).unwrap();
    assert_eq!(t.matrix, Matrix::space(0.));
    close(t.beam.radius, 1e-4, 1e-14);
    close(s.beam.radius, 2e-4, 1e-14);
    assert!(analyze_at(doc, Some(99)).is_err());
    let ring = include_str!("../../bin/examples/ring.rez");
    let [a, _] = analyze(ring).unwrap();
    let [b, _] = analyze_at(ring, Some(2)).unwrap();
    assert_ne!(a.matrix, b.matrix);
    close(
        a.matrix.stability(false).re,
        b.matrix.stability(false).re,
        1e-13,
    );
}

#[test]
fn legacy_surface_convention() {
    let mut doc: serde_json::Value =
        serde_json::from_str(include_str!("../../bin/examples/singlet_thick.rez")).unwrap();
    doc["schema_version"] = "2.0".into();
    doc["elements"][1]["params"]["R1"]["value"] = 0.into();
    let old = analyze(&doc.to_string()).unwrap();
    doc["schema_version"] = "2.1".into();
    doc["elements"][1]["params"]["R1"]["value"] = "inf".into();
    doc["elements"][1]["params"]["R2"]["value"] = 100.into();
    let current = analyze(&doc.to_string()).unwrap();
    assert_eq!(old[0].matrix, current[0].matrix);
}
