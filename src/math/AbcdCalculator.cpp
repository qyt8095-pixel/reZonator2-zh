#include "AbcdCalculator.h"

#include "../core/RustOptics.h"

AbcdCalculator::AbcdCalculator(double lambdaSI)
{
    _wavelenSI = qAbs(lambdaSI);
}

double AbcdCalculator::beamRadius(const Z::Matrix& m, double ior) const
{
    return calc(m, ior).beamRadius;
}

double AbcdCalculator::frontRadius(const Z::Matrix& m, double ior) const
{
    return calc(m, ior).frontRadius;
}

double AbcdCalculator::halfAngle(const Z::Matrix& m, double ior) const
{
    return calc(m, ior).halfAngle;
}

BeamResult AbcdCalculator::calc(const Z::Matrix& m, double ior) const
{
    const auto beam = RustOptics::rz_beam(RustOptics::pack(m), _wavelenSI, ior);
    return {beam.radius, beam.curvature, beam.halfAngle};
}

Z::PointTS AbcdCalculator::beamRadius(const Z::Matrix& mt, const Z::Matrix& ms, double ior) const
{
    return { beamRadius(mt, ior), beamRadius(ms, ior) };
}

Z::PointTS AbcdCalculator::frontRadius(const Z::Matrix &mt, const Z::Matrix& ms, double ior) const
{
    return { frontRadius(mt, ior), frontRadius(ms, ior) };
}

Z::PointTS AbcdCalculator::halfAngle(const Z::Matrix &mt, const Z::Matrix& ms, double ior) const
{
    return { halfAngle(mt, ior), halfAngle(ms, ior) };
}
