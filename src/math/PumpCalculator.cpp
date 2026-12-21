#include "PumpCalculator.h"

#include "../core/RustOptics.h"
#include "../core/Pump.h"
#include "../core/Protocol.h"

using namespace Z;

//--------------------------------------------------------------------------------
//                               PumpCalculatorImpl
//--------------------------------------------------------------------------------

class PumpCalculatorImpl final
{
    friend class PumpCalculator;
    using GetPumpParam = double (Z::ValueTS::*)() const;
    GetPumpParam getPumpParam;
    bool gauss = true;
    const char* id;
    double MI;
    double wavelen; // Schema wavelength, we always treat pumps as located in vacuum
    bool protocol;
    Complex inputQ {0, 0};
    RayVector inputRay {0, 0};

    PumpCalculatorImpl(PumpParams* pump, GetPumpParam f, const char* id, double lambda, bool writeProtocol):
        getPumpParam(f), id(id), wavelen(lambda), protocol(writeProtocol)
    {
        if (auto p = dynamic_cast<PumpParams_Waist*>(pump); p)
            initInput(p);
        else if (auto p = dynamic_cast<PumpParams_Front*>(pump); p)
            initInput(p);
        // InvComplex should be tested before Complex, because Complex is more generic
        else if (auto p = dynamic_cast<PumpParams_InvComplex*>(pump); p)
            initInput(p);
        else if (auto p = dynamic_cast<PumpParams_Complex*>(pump); p)
            initInput(p);
        else if (auto p = dynamic_cast<PumpParams_RayVector*>(pump); p)
            initInput(p);
        else if (auto p = dynamic_cast<PumpParams_TwoSections*>(pump); p)
            initInput(p);
        else
        {
            qCritical("Unsupported pump mode");
            if (writeProtocol)
                Z_ERROR("Unsupported pump mode");
        }
    }

    inline double paramValueSI(ParameterTS* param)
    {
        auto v = (param->value().*getPumpParam)();
        return param->value().unit()->toSi(v);
    }

    inline double paramValueInvSI(ParameterTS* param)
    {
        // When one wants to convert inverted non-SI to inverted SI units,
        // one can use fromSi() function as it have inverted action of toSi().
        auto v = (param->value().*getPumpParam)();
        return param->value().unit()->fromSi(v);
    }

    void initInput(PumpParams_Waist *pump)
    {
        MI = qAbs((pump->MI()->value().*getPumpParam)());
        const double z = paramValueSI(pump->distance());
        const double w0_hyper = paramValueSI(pump->waist());
        const double w0_equiv_2 = SQR(w0_hyper) / MI;
        const double z0_equiv = M_PI * w0_equiv_2 / wavelen;
        const double w_equiv_2 = w0_equiv_2 * (1 + SQR(z / z0_equiv));
        if (Double(z).almostEqual(Double(0)))
        {
            inputQ = 1.0 / Complex(0, wavelen / M_PI / w_equiv_2);
        }
        else
        {
            const double R_equiv = z * (1 + SQR(z0_equiv / z));
            inputQ = 1.0 / Complex(1.0 / R_equiv, wavelen / M_PI / w_equiv_2);
        }
        if (protocol)
            Z_INFO(id << "Q_in =" << Z::str(inputQ))
    }

    void initInput(PumpParams_Front *pump)
    {
        MI = qAbs((pump->MI()->value().*getPumpParam)());
        const double w_hyper = paramValueSI(pump->beamRadius());
        const double w_equiv_2 = SQR(w_hyper) / MI;
        const double R_equiv = paramValueSI(pump->frontRadius());
        inputQ = 1.0 / Complex(1.0 / R_equiv, wavelen / M_PI / w_equiv_2);
        if (protocol)
            Z_INFO(id << "Q_in =" << Z::str(inputQ))
    }

    void initInput(PumpParams_RayVector *pump)
    {
        gauss = false;
        const double y = paramValueSI(pump->radius());
        const double v = paramValueSI(pump->angle());
        const double z = paramValueSI(pump->distance());
        inputRay.set(y + z * tan(v), v);
    }

    void initInput(PumpParams_TwoSections *pump)
    {
        gauss = false;
        const double y1 = paramValueSI(pump->radius1());
        const double y2 = paramValueSI(pump->radius2());
        const double z = paramValueSI(pump->distance());
        inputRay.set(y2, atan((y2 - y1) / z));
    }

    void initInput(PumpParams_Complex *pump)
    {
        MI = qAbs((pump->MI()->value().*getPumpParam)());
        Complex q_inv_hyper = 1.0 / Complex(paramValueSI(pump->real()),
                                            paramValueSI(pump->imag()));
        inputQ = 1.0 / Complex(q_inv_hyper.real(),
                               q_inv_hyper.imag() * MI);
        if (protocol)
            Z_INFO(id << "Q_in =" << Z::str(inputQ))
    }

    void initInput(PumpParams_InvComplex *pump)
    {
        MI = qAbs((pump->MI()->value().*getPumpParam)());
        // Inverted complex beam parameter is measured in inverted units (1/m, 1/mm)
        // and value's unit actually means 1/unit for this case (e.g. mm means 1/mm).
        inputQ = 1.0 / Complex(paramValueInvSI(pump->real()),
                               paramValueInvSI(pump->imag()) * MI);
        if (protocol)
            Z_INFO(id << "Q_in =" << Z::str(inputQ))
    }

    BeamResult calcVector(const Matrix& matrix)
    {
        BeamResult beam;
        if (matrix.isReal())
        {
            RayVector output(inputRay, matrix);
            beam.beamRadius = output.Y;
            beam.halfAngle = output.V;
            beam.frontRadius = output.Y / sin(output.V);
        }
        else
        {
            // Geometric pump can't be used with complex matrices
            beam.beamRadius = Double::nan();
            beam.halfAngle = Double::nan();
            beam.frontRadius = Double::nan();
        }
        return beam;
    }

    BeamResult calcGauss(const Matrix& matrix, double ior)
    {
        const double lambda = wavelen / ior;

        const Complex q = matrix.multComplexBeam(inputQ);
        if (protocol)
            Z_INFO(id << "Q =" << Z::str(q) << "| 1/Q =" << Z::str(1.0 / q))
        const auto beam = RustOptics::rz_gaussian(RustOptics::pack(q), lambda, MI);
        return {beam.radius, beam.curvature, beam.halfAngle};
    }
};

//--------------------------------------------------------------------------------
//                                PumpCalculator
//--------------------------------------------------------------------------------

PumpCalculator::PumpCalculator(PumpParams* pump, double lambdaSI, bool writeProtocol)
{
    _implT = new PumpCalculatorImpl(pump, &ValueTS::rawValueT, "T", lambdaSI, writeProtocol);
    _implS = new PumpCalculatorImpl(pump, &ValueTS::rawValueS, "S", lambdaSI, writeProtocol);
}

PumpCalculator::~PumpCalculator()
{
    delete _implT;
    delete _implS;
}

BeamResult PumpCalculator::calc(PumpCalculatorImpl* impl, const Z::Matrix& matrix, double ior) const
{
    if (impl->gauss)
        return impl->calcGauss(matrix, ior);
    return impl->calcVector(matrix);
}

bool PumpCalculator::isGauss() const
{
    return _implT->gauss;
}

PointTS PumpCalculator::MI() const
{
    return { _implT->MI, _implS->MI };
}

Z::PointTS PumpCalculator::beamRadius(const Z::Matrix& mt, const Z::Matrix& ms, double ior) const
{
    auto resT = calcT(mt, ior);
    auto resS = calcS(ms, ior);
    return {resT.beamRadius, resS.beamRadius};
}

Z::PointTS PumpCalculator::frontRadius(const Z::Matrix &mt, const Z::Matrix& ms, double ior) const
{
    auto resT = calcT(mt, ior);
    auto resS = calcS(ms, ior);
    return {resT.frontRadius, resS.frontRadius};
}

Z::PointTS PumpCalculator::halfAngle(const Z::Matrix &mt, const Z::Matrix& ms, double ior) const
{
    auto resT = calcT(mt, ior);
    auto resS = calcS(ms, ior);
    return {resT.halfAngle, resS.halfAngle};
}
