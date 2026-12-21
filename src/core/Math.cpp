#include "RustOptics.h"
#include "Format.h"
#include "Math.h"

namespace Z {

namespace Const {
extern const double Pi = 3.14159265358979323846;
extern const double LightSpeed = 299792458.0; // m/sec, light speed in vacuum
}

//------------------------------------------------------------------------------
//                                 Matrix
//------------------------------------------------------------------------------

Matrix operator *(const Matrix &m1, const Matrix &m2)
{
    return RustOptics::unpack(RustOptics::rz_mul(RustOptics::pack(m1), RustOptics::pack(m2)));
}

void Matrix::operator *= (const Matrix &m)
{
    *this = *this * m;
}

void Matrix::operator *= (const Matrix *m)
{
    *this *= *m;
}

QString Matrix::str() const
{
    QString a = Z::isReal(A) ? Z::str(A.real()) : Z::str(A);
    QString b = Z::isReal(B) ? Z::str(B.real()) : Z::str(B);
    QString c = Z::isReal(C) ? Z::str(C.real()) : Z::str(C);
    QString d = Z::isReal(D) ? Z::str(D.real()) : Z::str(D);
    return QString("[A=%1; B=%2; C=%3; D=%4]").arg(a, b, c, d);
}

Complex Matrix::multComplexBeam(const Complex& c) const
{
    return RustOptics::unpack(RustOptics::rz_propagate(RustOptics::pack(*this), RustOptics::pack(c)));
}

Complex Matrix::det() const
{
    return RustOptics::unpack(RustOptics::rz_det(RustOptics::pack(*this)));
}

bool Matrix::isReal() const
{
    return A.imag() == 0 && B.imag() == 0 && C.imag() == 0 && D.imag() == 0;
}

//------------------------------------------------------------------------------
//                                RayVector
//------------------------------------------------------------------------------

RayVector::RayVector(const RayVector& in, const Matrix& m)
{
    // We don't use complex matrices with ray-vector pumps
    // See PumpCalculator.cpp PumpCalculatorImpl::calcVector()
    // See also CausticFunction::calculate()
    const auto ray = RustOptics::rz_ray(RustOptics::pack(m), in.Y, in.V);
    Y = ray.height;
    V = ray.slope;
}

QString RayVector::str() const
{
    return QString("[Y: %1; V: %2]").arg(Z::str(Y), Z::str(V));
}

} // namespace Z

