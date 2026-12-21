//! Paraxial optics. All lengths are in metres, angles in radians.
pub use num_complex::Complex64 as Complex;
use std::f64::consts::PI;
mod ffi;
pub mod grin;
pub mod schema;
pub mod trip;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matrix {
    pub a: Complex,
    pub b: Complex,
    pub c: Complex,
    pub d: Complex,
}

impl std::ops::Mul for Matrix {
    type Output = Self;
    fn mul(self, r: Self) -> Self {
        Self {
            a: self.a * r.a + self.b * r.c,
            b: self.a * r.b + self.b * r.d,
            c: self.c * r.a + self.d * r.c,
            d: self.c * r.b + self.d * r.d,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Beam {
    pub radius: f64,
    pub curvature: f64,
    pub half_angle: f64,
}

// Scale before division to avoid squaring a very large or small denominator.
// The real case also preserves the sign of a flat wavefront at B < 0.
fn divide(x: Complex, y: Complex) -> Complex {
    if y.im == 0.0 {
        return x / y.re;
    }
    let scale = y.re.abs().max(y.im.abs());
    (x / scale) / (y / scale)
}

impl Matrix {
    pub fn real(a: f64, b: f64, c: f64, d: f64) -> Self {
        Self {
            a: a.into(),
            b: b.into(),
            c: c.into(),
            d: d.into(),
        }
    }
    pub fn space(length: f64) -> Self {
        Self::real(1., length, 0., 1.)
    }
    pub fn det(self) -> Complex {
        self.a * self.d - self.b * self.c
    }
    pub fn propagate(self, q: Complex) -> Complex {
        divide(q * self.a + self.b, q * self.c + self.d)
    }
    pub fn ray(self, y: f64, v: f64) -> [f64; 2] {
        [y * self.a.re + v * self.b.re, y * self.c.re + v * self.d.re]
    }
    pub fn stability(self, squared: bool) -> Complex {
        let g = (self.a + self.d) * 0.5;
        if squared {
            1. - g * g
        } else {
            g
        }
    }
    pub fn stable(self) -> bool {
        self.stability(false).re.abs() < 1.
    }
    pub fn beam(self, wavelength: f64, index: f64) -> Beam {
        let trace = self.a + self.d;
        let g = trace * trace / 4.;
        if g.re > 1. {
            return Beam {
                radius: f64::NAN,
                curvature: f64::NAN,
                half_angle: f64::NAN,
            };
        }
        let inv_q = divide(
            (self.d - self.a) / 2. + Complex::i() * (1. - g).sqrt(),
            self.b,
        );
        let lambda = wavelength.abs() / index.abs();
        let w2 = lambda * PI.recip() / inv_q.im.abs();
        let t = PI * w2 / lambda * inv_q.re;
        let waist = (w2 / (1. + t * t)).sqrt();
        Beam {
            radius: w2.sqrt(),
            curvature: inv_q.re.recip(),
            half_angle: lambda * PI.recip() / waist,
        }
    }
}

impl Beam {
    /// Beam quality is M². Either convention for the imaginary part of q
    /// is accepted. Using |Im(q)| for the Rayleigh range avoids 0/0 at a waist.
    pub fn gaussian(q: Complex, wavelength_in_medium: f64, quality: f64) -> Self {
        let inv = divide(1.0.into(), q);
        let scale = wavelength_in_medium * quality / PI;
        Self {
            radius: (scale / inv.im.abs()).sqrt(),
            curvature: inv.re.recip(),
            half_angle: (scale / q.im.abs()).sqrt(),
        }
    }
}
pub mod optimizer;
pub mod project;
pub mod study;
