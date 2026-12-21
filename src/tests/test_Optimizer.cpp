#include "../core/Schema.h"
#include "../core/Elements.h"
#include "../io/SchemaReaderJson.h"
#include "../math/OptimizerFunction.h"
#include "../tests/TestUtils.h"

#include "testing/OriTestBase.h"

#include <QDir>
#include <QFile>
#include <QtMath>

//------------------------------------------------------------------------------
//  End-to-end tests for the Optimizer module.
//
//  The main case loads the repository example
//  `bin/examples/spherical_symm.rez` (symmetric two-mirror cavity,
//  L = 80 mm, R1 = R2 = 50 mm) and runs OptimizerFunction::run() on it,
//  cross-checking against the Python prototype
//  `calc/optimizer_prototype.py`.
//
//  Two facts about the example file matter here:
//
//  1. The file links both mirror radii to the single global parameter R0
//     (param_links: R0 -> M1.R and R0 -> M2.R), so M1.R and M2.R are NOT
//     free parameters on load. The test removes those links first, which
//     makes R1 and R2 independent variables, exactly like the prototype's
//     model (the link is a symmetry convenience of the example, not a
//     property of the cavity being optimized).
//
//  2. The prototype's optimum (L = 90, R1 = 45, R2 = 60) is the closest
//     point on the g = 0 surface *on its coarse grid* (L step 2 mm,
//     R step 5 mm). The continuous Nelder-Mead solver finds a point on the
//     same surface that is *closer* to the start (about L = 86.7, R1 = 53.9,
//     R2 = 47.6 in simulation, normalized distance 0.057 vs 0.122 for the
//     grid point). Both have g = 0 and merit = 0: the maximum-stability
//     optimum is a whole surface, not an isolated point, so the test
//     asserts merit ~= 0, g ~= 0 and "closer to the start than the grid
//     point", and separately verifies that the prototype point itself
//     evaluates to merit ~= 0.
//------------------------------------------------------------------------------

namespace Z {
namespace Tests {
namespace OptimizerTests {

namespace {

QString findExampleFile()
{
    QString appDir = qApp->applicationDirPath();
    for (const QString& candidate : QStringList{
        appDir + "/examples/spherical_symm.rez",
        appDir + "/../bin/examples/spherical_symm.rez",
        appDir + "/../../bin/examples/spherical_symm.rez",
        appDir + "/../examples/spherical_symm.rez",
    })
        if (QFile::exists(candidate))
            return QDir::cleanPath(candidate);
    return QString();
}

Schema* loadExampleSchema()
{
    QString fileName = findExampleFile();
    if (fileName.isEmpty())
        return nullptr;
    Schema* schema = new Schema;
    SchemaReaderJson reader(schema);
    reader.skipFuncWindows = true;
    reader.readFromFile(fileName);
    if (reader.report().hasErrors())
    {
        delete schema;
        return nullptr;
    }
    return schema;
}

/// Removes all parameter links touching the element's parameters.
/// Schema::removeParamLinks() does exactly this but is private, so the
/// test replicates it via the public paramLinks() list. Deleting a link
/// resets the target parameter's driver back to None.
void unlinkParams(Schema* schema, Element* elem)
{
    for (auto* param : elem->params())
        while (auto* link = schema->paramLinks()->byTarget(param))
        {
            schema->paramLinks()->removeOne(link);
            delete link;
        }
}

/// Loads the example and unlinks the two mirror radii from the global R0,
/// so that L, R1 and R2 are three independent free variables.
Schema* loadUnlinkedExampleSchema()
{
    Schema* schema = loadExampleSchema();
    if (!schema)
        return nullptr;
    auto* m1 = schema->element("M1");
    auto* m2 = schema->element("M2");
    if (!m1 || !m2)
    {
        delete schema;
        return nullptr;
    }
    unlinkParams(schema, m1);
    unlinkParams(schema, m2);
    return schema;
}

OptimizerFunction::Variable makeVariable(Element* elem, const QString& paramAlias,
                                         double minSi, double maxSi)
{
    OptimizerFunction::Variable var;
    var.element = elem;
    var.param = elem->param(paramAlias);
    var.isGlobalParam = false;
    var.mode = OptimizerFunction::VarMode::Continuous;
    var.minSi = minSi;
    var.maxSi = maxSi;
    var.startSi = var.param->value().toSi();
    return var;
}

/// Variables L in [1 mm, 200 mm], R1/R2 in [1 mm, 100 mm].
/// The 1 mm lower bounds stand in for 0: the validator rejects 0 because
/// R = 0 is unphysical (division by zero) and L = 0 is degenerate.
void addExampleVariables(OptimizerFunction& func, Schema* schema)
{
    func.variables() << makeVariable(schema->element("L"), "L", 0.001, 0.2);
    func.variables() << makeVariable(schema->element("M1"), "R", 0.001, 0.1);
    func.variables() << makeVariable(schema->element("M2"), "R", 0.001, 0.1);
}

double normalizedDistance(double L, double R1, double R2)
{
    double dL = (L - 0.080) / 0.2;
    double dR1 = (R1 - 0.050) / 0.1;
    double dR2 = (R2 - 0.050) / 0.1;
    return qSqrt(dL * dL + dR1 * dR1 + dR2 * dR2);
}

} // namespace

//------------------------------------------------------------------------------
//                        Stability center (prototype cross-check)
//------------------------------------------------------------------------------

namespace StabilityCenter {

TEST_METHOD(run_converges_to_max_stability)
{
    Schema* schema = loadUnlinkedExampleSchema();
    ASSERT_IS_NOT_NULL(schema)
    // The links are gone: both radii are free parameters now.
    ASSERT_IS_TRUE(schema->element("M1")->param("R")->valueDriver() == Z::ParamValueDriver::None)
    ASSERT_IS_TRUE(schema->element("M2")->param("R")->valueDriver() == Z::ParamValueDriver::None)

    OptimizerFunction func(schema);
    addExampleVariables(func, schema);

    OptimizerFunction::Target target;
    target.kind = OptimizerFunction::TargetKind::StabilityCenter;
    target.element = nullptr;
    target.weight = 1.0;
    func.targets() << target;

    TEST_LOG(QStringLiteral("validate: '%1'").arg(func.validate()))
    ASSERT_IS_TRUE(func.validate().isEmpty())

    func.run(500, nullptr, nullptr);

    TEST_LOG(QStringLiteral("ok=%1 hasResult=%2 err='%3'")
        .arg(func.ok()).arg(func.hasResult()).arg(func.errorText()))
    ASSERT_IS_TRUE(func.ok())
    ASSERT_IS_TRUE(func.hasResult())
    ASSERT_IS_TRUE(func.lastResult().converged)

    const auto& res = func.lastResult();
    TEST_LOG_DOUBLE(res.bestMerit)
    TEST_LOG_VALUE(res.iterations)
    TEST_LOG_VALUE(res.evaluations)
    TEST_LOG_DOUBLE(func.targets().at(0).currentSi)
    TEST_LOG_DOUBLE(res.bestValuesSi.at(0))
    TEST_LOG_DOUBLE(res.bestValuesSi.at(1))
    TEST_LOG_DOUBLE(res.bestValuesSi.at(2))
    TEST_LOG_DOUBLE(normalizedDistance(res.bestValuesSi.at(0), res.bestValuesSi.at(1), res.bestValuesSi.at(2)))
    // Merit ~= 0 means |g| ~= 0 on both planes (weight 1).
    ASSERT_IS_TRUE(res.bestMerit < 1e-9)
    // |g| at the optimum, recorded by the evaluator.
    ASSERT_IS_TRUE(func.targets().at(0).currentSi < 1e-4)

    double L = res.bestValuesSi.at(0);
    double R1 = res.bestValuesSi.at(1);
    double R2 = res.bestValuesSi.at(2);
    // Continuous optimum, simulated in advance (about 86.7 / 53.9 / 47.6 mm);
    // generous boxes guard against small path differences of the simplex.
    ASSERT_IS_TRUE(L > 0.075 && L < 0.100)
    ASSERT_IS_TRUE(R1 > 0.040 && R1 < 0.065)
    ASSERT_IS_TRUE(R2 > 0.035 && R2 < 0.060)
    // Closer to the start than the prototype's grid point (distance 0.1225).
    ASSERT_IS_TRUE(normalizedDistance(L, R1, R2) < 0.10)

    // Cross-check with the Python prototype: its grid optimum
    // (L = 90, R1 = 45, R2 = 60) lies on the same g = 0 surface,
    // so it must also evaluate to (almost) zero merit.
    double protoMerit = func.evaluate({0.09, 0.045, 0.06});
    TEST_LOG_DOUBLE(protoMerit)
    ASSERT_IS_TRUE(protoMerit < 1e-9)

    delete schema;
}

TEST_METHOD(apply_and_revert)
{
    Schema* schema = loadUnlinkedExampleSchema();
    ASSERT_IS_NOT_NULL(schema)

    OptimizerFunction func(schema);
    addExampleVariables(func, schema);

    OptimizerFunction::Target target;
    target.kind = OptimizerFunction::TargetKind::StabilityCenter;
    target.weight = 1.0;
    func.targets() << target;

    func.run(500, nullptr, nullptr);
    ASSERT_IS_TRUE(func.ok())
    ASSERT_IS_TRUE(func.hasResult())

    const auto& best = func.lastResult().bestValuesSi;

    func.apply();
    ASSERT_NEAR_DBL(schema->element("L")->param("L")->value().toSi(), best.at(0), 1e-12)
    ASSERT_NEAR_DBL(schema->element("M1")->param("R")->value().toSi(), best.at(1), 1e-12)
    ASSERT_NEAR_DBL(schema->element("M2")->param("R")->value().toSi(), best.at(2), 1e-12)

    func.revert();
    ASSERT_NEAR_DBL(schema->element("L")->param("L")->value().toSi(), 0.080, 1e-12)
    ASSERT_NEAR_DBL(schema->element("M1")->param("R")->value().toSi(), 0.050, 1e-12)
    ASSERT_NEAR_DBL(schema->element("M2")->param("R")->value().toSi(), 0.050, 1e-12)

    delete schema;
}

TEST_GROUP("OptimizerStabilityCenter",
           ADD_TEST(run_converges_to_max_stability),
           ADD_TEST(apply_and_revert),
           )
} // namespace StabilityCenter

//------------------------------------------------------------------------------
//                        Beam radius target / unstable penalty
//------------------------------------------------------------------------------

namespace BeamTarget {

TEST_METHOD(run_beam_radius_target)
{
    Schema* schema = loadUnlinkedExampleSchema();
    ASSERT_IS_NOT_NULL(schema)

    OptimizerFunction func(schema);
    addExampleVariables(func, schema);

    // Beam radius at M1: 0.18 mm at the start (analytic value for this
    // cavity), target 0.20 mm.
    // NOTE: the Python prototype quoted 4.51 mm for the "waist at M1",
    // but the round-trip eigenmode gives 0.18 mm at the mirror (verified
    // analytically: w^2 = (lambda*L/pi) * sqrt(g2/(g1*(1-g1*g2))) with
    // g1 = g2 = -0.6, lambda = 1026 nm); the test uses the correct value.
    OptimizerFunction::Target target;
    target.kind = OptimizerFunction::TargetKind::BeamRadiusT;
    target.element = schema->element("M1");
    target.targetSi = 0.0002;
    target.weight = 1.0;
    func.targets() << target;

    ASSERT_IS_TRUE(func.validate().isEmpty())

    // The beam branch must produce a non-trivial merit at the start
    // (relative error (0.18-0.20)/0.20 -> merit ~0.01), not the penalty.
    double startMerit = func.evaluate({0.08, 0.05, 0.05});
    TEST_LOG_DOUBLE(startMerit)
    ASSERT_IS_TRUE(startMerit > 0.002 && startMerit < 0.05)

    func.run(500, nullptr, nullptr);

    ASSERT_IS_TRUE(func.ok())
    ASSERT_IS_TRUE(func.hasResult())
    const auto& res = func.lastResult();
    TEST_LOG_DOUBLE(res.bestMerit)
    // w within 1% of the 0.20 mm target.
    ASSERT_IS_TRUE(res.bestMerit < 1e-4)
    double w = func.targets().at(0).currentSi;
    TEST_LOG_DOUBLE(w)
    ASSERT_IS_TRUE(qAbs(w - 0.0002) / 0.0002 < 0.01)

    delete schema;
}

TEST_METHOD(all_unstable_range_reports_error)
{
    Schema* schema = loadUnlinkedExampleSchema();
    ASSERT_IS_NOT_NULL(schema)

    OptimizerFunction func(schema);
    // L in [190, 200] mm, R1/R2 in [40, 60] mm: g is between 8 and 31
    // everywhere in this box, so no stable cavity exists here.
    func.variables() << makeVariable(schema->element("L"), "L", 0.19, 0.2);
    func.variables() << makeVariable(schema->element("M1"), "R", 0.04, 0.06);
    func.variables() << makeVariable(schema->element("M2"), "R", 0.04, 0.06);

    OptimizerFunction::Target target;
    target.kind = OptimizerFunction::TargetKind::StabilityCenter;
    target.weight = 1.0;
    func.targets() << target;

    ASSERT_IS_TRUE(func.validate().isEmpty())

    // The unstable-penalty branch: every sampled point returns the
    // continuous penalty (>= 1e4), the prescreen finds no stable start,
    // and the run reports that no stable combination exists.
    double startMerit = func.evaluate({0.19, 0.04, 0.04});
    TEST_LOG_DOUBLE(startMerit)
    ASSERT_IS_TRUE(startMerit >= 1e4)

    func.run(500, nullptr, nullptr);
    ASSERT_IS_FALSE(func.ok())
    ASSERT_IS_FALSE(func.hasResult())
    TEST_LOG(func.errorText())
    ASSERT_IS_TRUE(func.errorText().contains(QStringLiteral("稳定")))

    delete schema;
}

TEST_GROUP("OptimizerBeamTarget",
           ADD_TEST(run_beam_radius_target),
           ADD_TEST(all_unstable_range_reports_error),
           )
} // namespace BeamTarget

//------------------------------------------------------------------------------
//        New features: analytic check, kappa mapping, snap, antisymmetry
//------------------------------------------------------------------------------

namespace NewFeatures {

/// Symmetric two-mirror cavity built programmatically: M1/M2 R = 600 mm,
/// L = 500 mm, lambda = 1064 nm, SW. Analytic values:
/// g = 1 - L/R = 1/6; round-trip (A+D)/2 = 2*g^2 - 1 = -17/18.
/// Stability-center merit (weight 1) = 2*(17/18)^2 = 1.78395...,
/// currentSi = sqrt(2)*17/18 = 1.33573...
/// Waist at the cavity centre w0 = 316.5 um; spot at the mirror
/// w1 = 414.4 um (w1^2 = (lambda*L/pi)/sqrt(1-g^2)).
Schema* makeAnalyticCavity()
{
    Schema* schema = new Schema;
    schema->setTripType(TripType::SW);
    Z::Param::setSi(&schema->wavelength(), 1064e-9);
    auto* m1 = new ElemCurveMirror;
    m1->setLabel("M1");
    Z::Param::setSi(m1->param("R"), 600e-3);
    Z::Param::setSi(m1->param("Alpha"), 0.0);
    auto* d = new ElemEmptyRange;
    d->setLabel("L");
    Z::Param::setSi(d->paramLength(), 500e-3);
    auto* m2 = new ElemCurveMirror;
    m2->setLabel("M2");
    Z::Param::setSi(m2->param("R"), 600e-3);
    Z::Param::setSi(m2->param("Alpha"), 0.0);
    schema->insertElements({m1, d, m2}, -1, Arg::RaiseEvents(false));
    return schema;
}

TEST_METHOD(analytic_symmetric_cavity)
{
    Schema* schema = makeAnalyticCavity();

    // Stability center: merit = 2*(17/18)^2, current = sqrt(2)*17/18.
    OptimizerFunction func(schema);
    func.variables() << makeVariable(schema->element("L"), "L", 0.1, 1.0);
    func.variables() << makeVariable(schema->element("M1"), "R", 0.1, 1.0);
    func.variables() << makeVariable(schema->element("M2"), "R", 0.1, 1.0);
    OptimizerFunction::Target stab;
    stab.kind = OptimizerFunction::TargetKind::StabilityCenter;
    stab.weight = 1.0;
    func.targets() << stab;

    double merit = func.evaluate({0.5, 0.6, 0.6});
    double expectedMerit = 2.0 * (17.0 / 18.0) * (17.0 / 18.0);
    TEST_LOG_DOUBLE(merit)
    TEST_LOG_DOUBLE(expectedMerit)
    ASSERT_NEAR_DBL(merit, expectedMerit, 1e-9)
    double current = func.targets().at(0).currentSi;
    TEST_LOG_DOUBLE(current)
    ASSERT_NEAR_DBL(current, qSqrt(2.0) * 17.0 / 18.0, 1e-9)
    delete schema;

    // Beam radius at M1: analytic spot 414.4 um (see the header comment).
    Schema* schema2 = makeAnalyticCavity();
    OptimizerFunction func2(schema2);
    func2.variables() << makeVariable(schema2->element("L"), "L", 0.1, 1.0);
    func2.variables() << makeVariable(schema2->element("M1"), "R", 0.1, 1.0);
    func2.variables() << makeVariable(schema2->element("M2"), "R", 0.1, 1.0);
    OptimizerFunction::Target beam;
    beam.kind = OptimizerFunction::TargetKind::BeamRadiusT;
    beam.element = schema2->element("M1");
    beam.targetSi = 414.4e-6;
    beam.weight = 1.0;
    func2.targets() << beam;

    double beamMerit = func2.evaluate({0.5, 0.6, 0.6});
    double w = func2.targets().at(0).currentSi;
    TEST_LOG_DOUBLE(w)
    TEST_LOG_DOUBLE(beamMerit)
    ASSERT_IS_TRUE(qAbs(w - 414.4e-6) / 414.4e-6 < 0.005)
    ASSERT_IS_TRUE(beamMerit < 1e-6)

    delete schema2;
}

TEST_METHOD(kappa_zero_crossing_is_smooth)
{
    // L = 80 mm fixed, M1.R variable (kappa-mapped, [50, 500] mm),
    // M2.R = 200 mm fixed. Flat-mirror limit: g1 = 1, g2 = 0.6,
    // round-trip m = 2*0.6 - 1 = 0.2, merit = 2*0.2^2 = 0.08.
    Schema* schema = new Schema;
    schema->setTripType(TripType::SW);
    auto* m1 = new ElemCurveMirror;
    m1->setLabel("M1");
    Z::Param::setSi(m1->param("R"), 200e-3);
    Z::Param::setSi(m1->param("Alpha"), 0.0);
    auto* d = new ElemEmptyRange;
    d->setLabel("L");
    Z::Param::setSi(d->paramLength(), 80e-3);
    auto* m2 = new ElemCurveMirror;
    m2->setLabel("M2");
    Z::Param::setSi(m2->param("R"), 200e-3);
    Z::Param::setSi(m2->param("Alpha"), 0.0);
    schema->insertElements({m1, d, m2}, -1, Arg::RaiseEvents(false));

    // Static mapping checks: kappa = 1/R; the flat dead zone
    // (|kappa| < 1e-6/mm) writes back a very large R, not infinity.
    ASSERT_NEAR_DBL(OptimizerFunction::kappaFromR(0.05), 20.0, 1e-12)
    ASSERT_NEAR_DBL(OptimizerFunction::rFromKappa(0.0), OptimizerFunction::FLAT_MIRROR_R_SI, 1e-12)
    ASSERT_NEAR_DBL(OptimizerFunction::rFromKappa(0.5e-3), OptimizerFunction::FLAT_MIRROR_R_SI, 1e-12)
    ASSERT_NEAR_DBL(OptimizerFunction::rFromKappa(20.0), 0.05, 1e-12)

    OptimizerFunction func(schema);
    auto var = makeVariable(schema->element("M1"), "R", 0.05, 0.5);
    var.mapping = OptimizerFunction::Mapping::Curvature;
    func.variables() << var;
    OptimizerFunction::Target target;
    target.kind = OptimizerFunction::TargetKind::StabilityCenter;
    target.weight = 1.0;
    func.targets() << target;
    ASSERT_IS_TRUE(func.validate().isEmpty())

    // Merit continuity through the flat limit: R1 = +/-1e6 mm and
    // +/-1e5 mm (evaluate() takes SI values directly, no validation).
    double meritPlus6 = func.evaluate({1000.0});
    double meritMinus6 = func.evaluate({-1000.0});
    double meritPlus5 = func.evaluate({100.0});
    double meritMinus5 = func.evaluate({-100.0});
    TEST_LOG_DOUBLE(meritPlus6)
    TEST_LOG_DOUBLE(meritMinus6)
    TEST_LOG_DOUBLE(meritPlus5)
    TEST_LOG_DOUBLE(meritMinus5)
    double d6 = qAbs(meritPlus6 - meritMinus6);
    double d5 = qAbs(meritPlus5 - meritMinus5);
    // Analytic: 0.0799232 / 0.0800768 (diff ~1.54e-4) at +/-1e6 mm,
    // 0.079234 / 0.080770 (diff ~1.54e-3) at +/-1e5 mm.
    ASSERT_IS_TRUE(d6 < 1e-3)
    ASSERT_IS_TRUE(d6 < d5)
    ASSERT_IS_TRUE(qAbs(meritPlus6 - 0.08) < 1e-3)
    ASSERT_IS_TRUE(qAbs(meritMinus6 - 0.08) < 1e-3)

    // End-to-end: the kappa-mapped Nelder-Mead run converges.
    OptimizerFunction func2(schema);
    func2.variables() << makeVariable(schema->element("L"), "L", 0.001, 0.2);
    auto var2 = makeVariable(schema->element("M1"), "R", 0.05, 0.5);
    var2.mapping = OptimizerFunction::Mapping::Curvature;
    func2.variables() << var2;
    OptimizerFunction::Target target2;
    target2.kind = OptimizerFunction::TargetKind::StabilityCenter;
    target2.weight = 1.0;
    func2.targets() << target2;
    ASSERT_IS_TRUE(func2.validate().isEmpty())
    func2.run(500, nullptr, nullptr);
    ASSERT_IS_TRUE(func2.ok())
    ASSERT_IS_TRUE(func2.hasResult())
    TEST_LOG_DOUBLE(func2.lastResult().bestMerit)
    ASSERT_IS_TRUE(func2.lastResult().bestMerit < 1e-9)

    delete schema;
}

TEST_METHOD(snap_kappa_metric_and_retune)
{
    // Snap distance is measured in kappa, not in R:
    // R* = 300 mm (kappa 3.33/m); library {200, 500} mm has kappa
    // {5, 2}/m, so the kappa-nearest is 500 mm while the R-nearest
    // would be 200 mm. With 300 mm in the library it wins outright.
    ASSERT_NEAR_DBL(OptimizerFunction::snapRadiusKappa(0.3, {0.2, 0.5}), 0.5, 1e-12)
    ASSERT_NEAR_DBL(OptimizerFunction::snapRadiusKappa(0.3, {0.2, 0.3, 0.5}), 0.3, 1e-12)
    // R* = 2000 mm (kappa 0.5/m); library {500 mm, flat} has kappa
    // {2, 0}/m, so the flat mirror (kappa 0) is nearer than 500 mm.
    ASSERT_NEAR_DBL(OptimizerFunction::snapRadiusKappa(2.0, {0.5, 0.0}),
                    OptimizerFunction::FLAT_MIRROR_R_SI, 1e-12)

    Schema* schema = loadUnlinkedExampleSchema();
    ASSERT_IS_NOT_NULL(schema)

    OptimizerFunction func(schema);
    addExampleVariables(func, schema);
    // Kappa-mapped radii; the library is {40, 50, 60} mm.
    func.variables()[1].mapping = OptimizerFunction::Mapping::Curvature;
    func.variables()[2].mapping = OptimizerFunction::Mapping::Curvature;
    func.setSnapLibrary({0.04, 0.05, 0.06});

    OptimizerFunction::Target target;
    target.kind = OptimizerFunction::TargetKind::StabilityCenter;
    target.weight = 1.0;
    func.targets() << target;
    ASSERT_IS_TRUE(func.validate().isEmpty())

    func.run(500, nullptr, nullptr);
    ASSERT_IS_TRUE(func.ok())
    ASSERT_IS_TRUE(func.hasResult())
    ASSERT_IS_TRUE(func.lastResult().bestMerit < 1e-9)

    auto report = func.snapAndRetune(500, nullptr, nullptr);
    TEST_LOG_DOUBLE(report.meritContinuous)
    TEST_LOG_DOUBLE(report.meritSnappedRaw)
    TEST_LOG_DOUBLE(report.meritSnappedTuned)
    ASSERT_IS_TRUE(report.performed)
    ASSERT_IS_FALSE(report.fellBack)
    // The retune can only improve on the raw snapped point, and the
    // snapped point cannot beat the unconstrained continuous optimum.
    ASSERT_IS_TRUE(report.meritContinuous <= report.meritSnappedTuned + 1e-9)
    ASSERT_IS_TRUE(report.meritSnappedTuned <= report.meritSnappedRaw + 1e-9)
    // The snapped radii are library values.
    const auto& best = func.lastResult().bestValuesSi;
    auto isLibrary = [](double r) {
        return qAbs(r - 0.04) < 1e-12 || qAbs(r - 0.05) < 1e-12 || qAbs(r - 0.06) < 1e-12;
    };
    ASSERT_IS_TRUE(isLibrary(best.at(1)))
    ASSERT_IS_TRUE(isLibrary(best.at(2)))

    delete schema;
}

TEST_METHOD(stability_penalty_is_antisymmetric)
{
    // M1 flat, L = 80 mm, M2 R = 200 mm tilted by Alpha = 60 deg.
    // Effective radii: R_T = R*cos(a) = 100 mm, R_S = R/cos(a) = 400 mm;
    // g2T = 1 - 80/100 = 0.2, g2S = 1 - 80/400 = 0.8; with the flat M1
    // (g1 = 1) the round-trip m_T = 2*0.2 - 1 = -0.6, m_S = +0.6.
    // The stability-center merit is m_T^2 + m_S^2 = 0.72 -- the two
    // planes do NOT cancel: a ((mT+mS)/2)^2 formula would wrongly give 0.
    Schema* schema = new Schema;
    schema->setTripType(TripType::SW);
    auto* m1 = new ElemFlatMirror;
    m1->setLabel("M1");
    auto* d = new ElemEmptyRange;
    d->setLabel("L");
    Z::Param::setSi(d->paramLength(), 80e-3);
    auto* m2 = new ElemCurveMirror;
    m2->setLabel("M2");
    Z::Param::setSi(m2->param("R"), 200e-3);
    Z::Param::setSi(m2->param("Alpha"), qDegreesToRadians(60.0));
    schema->insertElements({m1, d, m2}, -1, Arg::RaiseEvents(false));

    OptimizerFunction func(schema);
    func.variables() << makeVariable(schema->element("L"), "L", 0.001, 0.2);
    OptimizerFunction::Target target;
    target.kind = OptimizerFunction::TargetKind::StabilityCenter;
    target.weight = 1.0;
    func.targets() << target;

    double merit = func.evaluate({0.08});
    double current = func.targets().at(0).currentSi;
    TEST_LOG_DOUBLE(merit)
    TEST_LOG_DOUBLE(current)
    ASSERT_NEAR_DBL(merit, 0.72, 1e-3)
    ASSERT_NEAR_DBL(current, qSqrt(0.72), 1e-3)

    delete schema;
}

TEST_GROUP("OptimizerNewFeatures",
           ADD_TEST(analytic_symmetric_cavity),
           ADD_TEST(kappa_zero_crossing_is_smooth),
           ADD_TEST(snap_kappa_metric_and_retune),
           ADD_TEST(stability_penalty_is_antisymmetric),
           )
} // namespace NewFeatures

//------------------------------------------------------------------------------

TEST_GROUP("Optimizer",
           ADD_GROUP(StabilityCenter),
           ADD_GROUP(BeamTarget),
           ADD_GROUP(NewFeatures),
           )

} // namespace OptimizerTests
} // namespace Tests
} // namespace Z
