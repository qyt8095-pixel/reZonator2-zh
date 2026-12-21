//! Value-only ABI shared with src/core/RustOptics.h. No borrowed buffers.
use crate::{Beam, Complex, Matrix};

#[no_mangle]
pub extern "C" fn rz_mul(l: Matrix, r: Matrix) -> Matrix {
    l * r
}
#[no_mangle]
pub extern "C" fn rz_det(m: Matrix) -> Complex {
    m.det()
}
#[no_mangle]
pub extern "C" fn rz_propagate(m: Matrix, q: Complex) -> Complex {
    m.propagate(q)
}
#[no_mangle]
pub extern "C" fn rz_ray(m: Matrix, y: f64, v: f64) -> Ray {
    let [height, slope] = m.ray(y, v);
    Ray { height, slope }
}
#[repr(C)]
pub struct Ray {
    height: f64,
    slope: f64,
}
#[no_mangle]
pub extern "C" fn rz_stability(m: Matrix, squared: bool) -> Complex {
    m.stability(squared)
}
#[no_mangle]
pub extern "C" fn rz_stable(m: Matrix) -> bool {
    m.stable()
}
#[no_mangle]
pub extern "C" fn rz_beam(m: Matrix, wavelength: f64, index: f64) -> Beam {
    m.beam(wavelength, index)
}

#[no_mangle]
pub extern "C" fn rz_gaussian(q: Complex, wavelength: f64, quality: f64) -> Beam {
    Beam::gaussian(q, wavelength, quality)
}

#[no_mangle]
pub extern "C" fn rz_gradient(l: f64, n: f64, f: f64) -> f64 {
    crate::grin::gradient(l, n, f).unwrap_or(f64::NAN)
}
#[no_mangle]
pub extern "C" fn rz_focus(l: f64, n: f64, n2: f64) -> f64 {
    crate::grin::focus(l, n, n2).unwrap_or(f64::NAN)
}

#[repr(C)]
pub struct TripStep {
    index: i32,
    reverse: bool,
}
#[no_mangle]
pub extern "C" fn rz_step(mode: i32, count: i32, reference: i32, position: i32) -> TripStep {
    use crate::trip::Trip;
    let end = TripStep {
        index: -1,
        reverse: false,
    };
    if count <= 0 || reference < 0 || position < 0 {
        return end;
    }
    let trip = match mode {
        0 => Trip::Standing,
        1 => Trip::Ring,
        2 => Trip::SinglePass,
        _ => return end,
    };
    match trip.step(count as usize, reference as usize, position as usize) {
        Some(s) => TripStep {
            index: s.index as i32,
            reverse: s.reverse,
        },
        None => end,
    }
}
