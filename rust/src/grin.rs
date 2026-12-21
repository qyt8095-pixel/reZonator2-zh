//! Gradient-index lens equations, with SI parameters.

pub fn focus(length: f64, index: f64, gradient: f64) -> Option<f64> {
    if !(length > 0.
        && index > 0.
        && length.is_finite()
        && index.is_finite()
        && gradient.is_finite())
    {
        return None;
    }
    if gradient == 0. {
        return Some(f64::INFINITY);
    }
    let g = (gradient.abs() / index).sqrt();
    let x = g * length;
    let slope = if gradient < 0. { -x.tanh() } else { x.tan() };
    Some(1. / slope / index / g)
}

/// Match GrinCalculator's 0.1 sampling grid and residual tolerance. Changing
/// the bracket can select a different branch of tan for existing projects.
pub fn gradient(length: f64, index: f64, focus: f64) -> Option<f64> {
    if !(length > 0.
        && index > 0.
        && length.is_finite()
        && index.is_finite()
        && focus != 0.
        && focus.is_finite())
    {
        return None;
    }
    let equation = |x: f64| {
        let slope = if focus > 0. { x.tan() } else { x.tanh() };
        x * focus.abs() * index * slope - length
    };
    let (mut lo, mut hi) = (0., 0.);
    // Bound both stages, including the old unbounded initial search.
    for _ in 0..100_000 {
        if equation(hi) >= 0. {
            break;
        }
        lo = hi;
        hi += 0.1;
    }
    if equation(hi) < 0. {
        return None;
    }
    let mut x = hi;
    for _ in 0..1000 {
        let y = equation(x);
        if y.abs() <= 1e-8 {
            let g = x / length;
            let result = index * g * g * focus.signum();
            return result.is_finite().then_some(result);
        }
        if y < 0. {
            lo = x
        } else {
            hi = x
        }
        let next = (lo + hi) * 0.5;
        if next == x {
            break;
        }
        x = next;
    }
    None
}
