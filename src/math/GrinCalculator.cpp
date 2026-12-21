#include "GrinCalculator.h"

#include "../core/RustOptics.h"
#include "core/OriFloatingPoint.h"
#include <QApplication>

namespace GrinCalculator {

GrinResult check_params(const double& L, const double& n0)
{
    if (L <= 0) return GrinResult::fail(qApp->translate("GrinCalculator", "L 必须为正"));
    if (n0 <= 0) return GrinResult::fail(qApp->translate("GrinCalculator", "n0 必须为正"));
    return GrinResult::ok(0);
}

GrinResult calc_focus(const double& L, const double& n0, const double& n2)
{
    auto res = check_params(L, n0);
    if (!res.ok()) return res;

    if (Double(n2).is(0))
        return GrinResult::ok(Double::infinity());

    const double focus = RustOptics::rz_focus(L, n0, n2);
    if (qIsNaN(focus))
        return GrinResult::fail(qApp->translate("GrinCalculator", "无效的梯度参数"));
    return GrinResult::ok(focus);
}

// The algorithm is driven by the shape of equation
// see $PROJECT/calc/grin_focus_assessment.png
// and $PROJECT/calc/grin_focus_assessment.ipynb
GrinResult solve_n2(const double& L, const double& n0, const double& F)
{
    auto res = check_params(L, n0);
    if (!res.ok()) return res;

    if (Double(F).is(0))
        return GrinResult::fail(qApp->translate("GrinCalculator", "F 不得为 0"));

    const double gradient = RustOptics::rz_gradient(L, n0, F);
    if (qIsNaN(gradient))
        return GrinResult::fail(qApp->translate("GrinCalculator", "无法根据焦距求解 n2"));
    return GrinResult::ok(gradient);
}

} // namespace GrinCalculator
