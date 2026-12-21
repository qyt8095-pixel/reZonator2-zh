#include "../core/RustOptics.h"
#include "RoundTripCalculator.h"

#include "../core/Schema.h"
#include "../core/Element.h"

RoundTripCalculator::RoundTripCalculator(Schema *owner, Element *ref)
{
    _schema = owner;
    _reference = ref;
    if (_schema->indexOf(_reference) == -1)
        _reference = nullptr;
}

void RoundTripCalculator::calcRoundTrip(bool splitRange)
{
    _splitRange = splitRange;

    reset();

    if (!_reference) {
        _error = qApp->translate("Round-trip error", "未设置参考元件");
        return;
    }
    if (_reference->disabled()) {
        _error = qApp->translate("Round-trip error", "参考元件 %1 已禁用").arg(_reference->displayLabel());
        return;
    }

    auto elems = _schema->activeElements();
    if (elems.isEmpty()) {
        _error = qApp->translate("Round-trip error", "光路图中没有活动元件");
        return;
    }

    const int ref = elems.indexOf(_reference);
    const auto type = _schema->tripType();
    const auto mode = type == TripType::SW ? RustOptics::Standing :
                      type == TripType::RR ? RustOptics::Ring : RustOptics::SinglePass;
    for (int i = 0; ; ++i) {
        const auto step = RustOptics::rz_step(mode, elems.size(), ref, i);
        if (step.index < 0) break;
        _roundTrip.push_back({elems.at(step.index), step.reverse});
    }
    if (type == TripType::SP)
        collectMatricesSP();
    else
        collectMatrices();
}

void RoundTripCalculator::reset()
{
    _error.clear();
    _matrixInfo.clear();
    _roundTrip.clear();
    _matrsT.clear();
    _matrsS.clear();
    _mt.unity();
    _ms.unity();
}

void RoundTripCalculator::collectMatrices()
{
    int i = 0;
    int c = _roundTrip.size();

    ElemAsRange range;
    if (_splitRange)
        range = _reference->asRange();
    // part of the range from current point to the next element
    if (range)
    {
        _matrixInfo << MatrixInfo{.owner = range->elem, .kind = MatrixInfo::LEFT_HALF};
        _matrsT << range->pMt1();
        _matrsS << range->pMs1();
        i++;
    }
    // all other elements as a whole
    while (i < c)
    {
        const auto& item = _roundTrip.at(i);
        if (item.secondPass)
        {
            _matrsT << item.element->pMt_inv();
            _matrsS << item.element->pMs_inv();
            _matrixInfo << MatrixInfo{
                 .owner = item.element,
                 .kind = item.element->hasOption(Element_Asymmetrical) ? MatrixInfo::BACK_PASS : MatrixInfo::WHOLE
            };
        }
        else
        {
            _matrsT << item.element->pMt();
            _matrsS << item.element->pMs();
            _matrixInfo << MatrixInfo{.owner = item.element, .kind = MatrixInfo::WHOLE};
        }
        i++;
    }
    // remaining part of the range under investigation
    if (range)
    {
        _matrixInfo << MatrixInfo{.owner = range->elem, .kind = MatrixInfo::RIGHT_HALF};
        _matrsT << range->pMt2();
        _matrsS << range->pMs2();
    }
}

void RoundTripCalculator::collectMatricesSP()
{
    int i = 0;
    int c = _roundTrip.size();
    // part of range from current point to next element
    if (_splitRange && i < c)
    {
        auto range = _roundTrip.at(i).element->asRange();
        if (range)
        {
            _matrixInfo << MatrixInfo{.owner = range->elem, .kind = MatrixInfo::LEFT_HALF};
            _matrsT << range->pMt1();
            _matrsS << range->pMs1();
            i++;
        }
    }
    // all other element as whole
    while (i < c)
    {
        const auto& item = _roundTrip.at(i);
        _matrixInfo << MatrixInfo{.owner = item.element, .kind = MatrixInfo::WHOLE};
        auto dynamicElem = item.element->asDynamic();
        if (dynamicElem)
        {
            _matrsT << dynamicElem->pMt_dyn();
            _matrsS << dynamicElem->pMs_dyn();
        }
        else
        {
            _matrsT << item.element->pMt();
            _matrsS << item.element->pMs();
        }
        i++;
    }
}

void RoundTripCalculator::multMatrix(const char *reason)
{
    Q_UNUSED(reason) // debug parameter

    _mt.unity();
    _ms.unity();
    for (int i = 0; i < _matrsT.size(); i++)
    {
        _mt *= _matrsT[i];
        _ms *= _matrsS[i];
    }
}

Z::PointTS RoundTripCalculator::stability() const
{
    return {
        calcStability(_mt, _stabilityCalcMode),
        calcStability(_ms, _stabilityCalcMode)
    };
}

double RoundTripCalculator::stability(Z::WorkPlane ts) const
{
    return ts == Z::T
        ? calcStability(_mt, _stabilityCalcMode)
        : calcStability(_ms, _stabilityCalcMode);
}

double RoundTripCalculator::stability(Z::WorkPlane ts, Z::Enums::StabilityCalcMode mode) const
{
    return ts == Z::T
        ? calcStability(_mt, mode)
        : calcStability(_ms, mode);
}

Z::PointComplexTS RoundTripCalculator::stabilityCplx() const
{
    return {
        calcStabilityCplx(_mt, _stabilityCalcMode),
        calcStabilityCplx(_ms, _stabilityCalcMode)
    };
}

bool RoundTripCalculator::isStable(const Z::Matrix& m) const
{
    // The most generic stability condition suitable for all-complex matrices
    // follows from the equation for self-consisten complex beam parameter:
    //
    // 1/q = (D-A)/2B ± i/B*√(1-g²)  where g=(A+D)/2
    // w² = λ/π/Im(1/q)
    // Im(1/q) != 0 --> stable
    //
    // The sign is not important because we can choose any solution from ±
    // but zero value gets an infinite beam radius which has no sence.
    // The problem is that comparison with zero is a very weak condition for float numbers.
    //
    // For systems with complex matrices either real of complex part
    // of stability parameter can be used for stability analysis.
    // Stability condition applied to the real part is the same as in system with pure real matrices.
    // There can be defined another condition for imaginary part,
    // but we use only the real part for consistency with pure real systems.
    // See also $PROJECT_ROOT/calc/complex_stability.ipynb

    return RustOptics::rz_stable(RustOptics::pack(m));
}

double RoundTripCalculator::calcStability(const Z::Matrix& m, Z::Enums::StabilityCalcMode mode) const
{
    return calcStabilityCplx(m, mode).real();
}

Z::Complex RoundTripCalculator::calcStabilityCplx(const Z::Matrix &m, Z::Enums::StabilityCalcMode mode) const
{
    const bool squared = mode == Z::Enums::StabilityCalcMode::Squared;
    return RustOptics::unpack(RustOptics::rz_stability(RustOptics::pack(m), squared));
}

QList<Element*> RoundTripCalculator::roundTrip() const
{
    Elements elements;
    foreach (auto& item, _roundTrip)
        elements.append(item.element);
    return elements;
}

QString RoundTripCalculator::roundTripStr() const
{
    QStringList res;
    foreach (auto& item, _roundTrip)
        res << item.element->displayLabel();
    return res.join(' ');
}

//------------------------------------------------------------------------------
//                               namespace Calc
//------------------------------------------------------------------------------

namespace Calc {

Z::PairTS<bool> isStable(Schema *schema)
{
    auto elems = schema->activeElements();
    RoundTripCalculator c(schema, elems.isEmpty() ? nullptr : elems.first());
    c.calcRoundTrip();
    c.multMatrix("global::isStable");
    return c.isStable();
}

} // namespace Calc
