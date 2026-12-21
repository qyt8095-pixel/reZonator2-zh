#pragma once
#include "Math.h"

// Mirror the repr(C) values in rust/src. Never pass std::complex across the ABI.
namespace RustOptics {
struct Complex { double re, im; };
struct Matrix { Complex a, b, c, d; };
struct Ray { double height, slope; };
struct Beam { double radius, curvature, halfAngle; };

struct TripStep { int index; bool reverse; };
enum TripMode { Standing = 0, Ring = 1, SinglePass = 2 };

extern "C" {
TripStep rz_step(int mode, int count, int reference, int position);
double rz_gradient(double length, double index, double focus);
double rz_focus(double length, double index, double gradient);
Matrix rz_mul(Matrix, Matrix);
Complex rz_det(Matrix);
Complex rz_propagate(Matrix, Complex);
Ray rz_ray(Matrix, double, double);
Complex rz_stability(Matrix, bool squared);
bool rz_stable(Matrix);
Beam rz_gaussian(Complex, double wavelengthInMedium, double quality);
Beam rz_beam(Matrix, double wavelength, double index);
}

inline Complex pack(Z::Complex z) { return {z.real(), z.imag()}; }
inline Matrix pack(const Z::Matrix& m) {
    return {pack(m.A), pack(m.B), pack(m.C), pack(m.D)};
}
inline Z::Complex unpack(Complex z) { return {z.re, z.im}; }
inline Z::Matrix unpack(Matrix m) {
    return {unpack(m.a), unpack(m.b), unpack(m.c), unpack(m.d)};
}
}
