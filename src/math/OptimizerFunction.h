#ifndef OPTIMIZER_FUNCTION_H
#define OPTIMIZER_FUNCTION_H

#include "FunctionBase.h"
#include "../core/CommonTypes.h"

#include <cstdint>
#include <functional>
#include <memory>

class BeamCalculator;
class ElementEventsLocker;

/**
    One-click cavity optimizer: searches for the values of chosen schema
    parameters that minimize a weighted merit function built from beam
    radius targets, astigmatism and stability centering.

    The search itself is done by a derivative-free Nelder-Mead simplex
    (see OptimizerSolver) in a normalized [0,1] space; discrete variables
    (e.g. stock mirror radii) are enumerated in an outer loop.

    During the search, parameter values are changed under
    ElementEventsLocker + Z::ParamValueBackup, so the schema UI is not
    refreshed on every iteration; the original values are restored when
    the run finishes. The user then reviews the result and explicitly
    applies it (apply()) or reverts to the pre-run values (revert()).
*/
class OptimizerFunction : public FunctionBase
{
public:
    FUNC_ALIAS("Optimizer")
    FUNC_NAME(QT_TRANSLATE_NOOP("Function Name", "谐振腔优化"))
    FUNC_ICON(":/toolbar/func_optimizer")
    FUNC_HELP(help_topic())
    static QString help_topic() { return "func_optimizer.html"; }

    /// Merit returned when a merit value is not finite (NaN/Inf guard).
    /// Unstable cavities get a smaller, continuous penalty instead (see
    /// OptimizerFunction.cpp), so the simplex can climb back into the
    /// stability region instead of going blind on a flat plateau.
    static constexpr double PENALTY_UNSTABLE = 1e9;

    /// Merit at the stability boundary: unstable points return
    /// UNSTABLE_BASE + UNSTABLE_SLOPE * (overshoot)^2, always above any
    /// merit reachable inside the stability region.
    static constexpr double UNSTABLE_BASE = 1e4;
    static constexpr double UNSTABLE_SLOPE = 1e5;

    /// Penalty for a fixed-total-length group whose dependent variable is
    /// pushed out of its [min, max] range: same constants and same shape
    /// as the instability penalty (a constant plus a slope times the
    /// squared overshoot), so it sits on the same merit scale -- above any
    /// merit reachable with the constraint satisfied. The overshoot is
    /// normalized by the dependent variable's range span (dimensionless,
    /// like |g| - 1 for the instability penalty), otherwise a length
    /// overshoot in meters would square to a negligible number.
    static constexpr double GROUP_PENALTY_BASE = UNSTABLE_BASE;
    static constexpr double GROUP_PENALTY_SLOPE = UNSTABLE_SLOPE;

    /// Max number of discrete candidate combinations in the outer loop.
    static constexpr int MAX_DISCRETE_COMBINATIONS_PURE = 50000;
    static constexpr int MAX_DISCRETE_COMBINATIONS_MIXED = 2048;

    /// Max total merit evaluations per run() (all discrete combinations
    /// and Nelder-Mead runs together).
    static constexpr int MAX_TOTAL_EVALUATIONS = 50000;

    /// Global-sampling budget: the deterministic prescreen (Halton points
    /// plus fixed-seed pseudo-random starts) may use at most a quarter of
    /// the total evaluation budget; the rest is shared by the Nelder-Mead
    /// refinements of the discrete branches (see run()).
    static constexpr int PRESCREEN_BUDGET = MAX_TOTAL_EVALUATIONS / 4;

    /// Multi-start refinement: at most this many distinct prescreen starts
    /// are refined with Nelder-Mead per discrete combination.
    static constexpr int MAX_MULTISTART_POINTS = 3;

    /// Minimum normalized-space Euclidean separation between two
    /// multi-start points (duplicate starts closer than this are dropped).
    static constexpr double MULTISTART_MIN_SEPARATION = 0.08;

    /// Fixed seed of the deterministic multi-start sampler. The engine is
    /// std::mt19937_64 with a hand-written [0,1) conversion (see
    /// OptimizerFunction.cpp); std::uniform_real_distribution and
    /// QRandomGenerator are deliberately not used, so the sequence is
    /// identical on every platform and every run.
    static constexpr uint64_t MULTISTART_SEED = 0x9E3779B97F4A7C15ULL;

    /// Curvature mapping: |κ| at or below this value (SI, 1/m) counts as a
    /// flat mirror. 1e-3 /m is 1e-6 /mm.
    static constexpr double KAPPA_FLAT_DEADZONE = 1e-3;

    /// Radius written back for a flat mirror (SI, meters): 1e6 mm.
    /// Its κ = 1e-6 /mm sits exactly on the flat dead-zone boundary, so
    /// reading it back normalizes to κ = 0.
    static constexpr double FLAT_MIRROR_R_SI = 1000.0;

    /// Speed of light (m/s), for the equivalent repetition rate of a
    /// fixed-optical-path group.
    static constexpr double SPEED_OF_LIGHT_SI = 299792458.0;

    enum class VarMode { Continuous, Discrete };

    /// How a continuous variable is parameterized for the solver.
    /// Linear is the original behaviour (uniform steps in the SI value).
    /// Curvature optimizes κ = 1/R instead of R: κ crosses zero smoothly
    /// at the flat mirror, so the solver steps uniformly in optical power
    /// instead of stalling near R = ±∞. Only for continuous-mode R
    /// variables; discrete variables always use Linear.
    enum class Mapping { Linear, Curvature };

    struct Variable
    {
        Element* element = nullptr;     ///< Owning element (or global params element).
        Z::Parameter* param = nullptr;  ///< Optimized parameter (not owned).
        bool enabled = true;
        bool isGlobalParam = false;     ///< True when param belongs to schema global parameters.
        VarMode mode = VarMode::Continuous;
        Mapping mapping = Mapping::Linear;
        double minSi = 0;               ///< Continuous mode: lower bound (SI).
        double maxSi = 0;               ///< Continuous mode: upper bound (SI).
        QVector<double> candidatesSi;   ///< Discrete mode: candidate values (SI).
        double startSi = 0;             ///< Value before the run (SI), for Revert.

        QString displayName() const;
    };

    enum class TargetKind { BeamRadiusT, BeamRadiusS, Astigmatism, StabilityCenter };

    /**
        Fixed-total-length group: a set of length variables whose sum is
        held constant while the individual lengths are optimized.

        The LAST enabled member (in variable-table order) is the dependent
        variable: it is not a free search dimension, its value is always
        computed from the group's fixed total (see below). The Nelder-Mead
        vector therefore contains only the remaining enabled members. If
        the computed dependent value falls outside its [minSi, maxSi]
        range, the evaluation returns the group penalty (see
        GROUP_PENALTY_BASE), so the search steers away from the infeasible
        region instead of going blind on a flat plateau.

        Kind::Geometric pins the physical total length:
            L_dep = totalSi - sum(L_i).
        Kind::Optical pins the total optical path (single pass), which
        pins the repetition rate of a mode-locked cavity:
            L_dep = (totalSi - sum(n_i * L_i)) / n_dep.
        Each member carries its refractive index n (memberN, parallel to
        members; a missing entry defaults to 1.0, i.e. air / free space).
        For a medium member n comes from the element's own refractive
        index parameter ("n") and may be overridden per member in the UI;
        n itself must never be an optimization variable (validate()
        rejects that). The optical path of a member is n * L with L the
        member's length parameter: for a Brewster crystal this is correct
        only when L is the in-crystal path length, not the normal
        thickness -- see the note in OptimizerFunction.cpp.

        Members must be continuous-mode length variables (linear
        dimension, not a curvature R or focal length F); the same variable
        may belong to at most one group. See validateGroup().
    */
    enum class GroupKind { Geometric, Optical };

    struct LengthGroup
    {
        QVector<int> members;   ///< Indices into _vars, in table order.
        QVector<double> memberN; ///< Per-member refractive index (Optical kind); missing entries are 1.0.
        double totalSi = 0;     ///< Fixed total length (SI, meters) or total optical path (SI, meters).
        bool enabled = true;
        GroupKind kind = GroupKind::Geometric;

        /// Refractive index of the member at position `pos` in members
        /// (1.0 when the group is Geometric or the entry is missing).
        double memberNAt(int pos) const
        {
            return (pos >= 0 && pos < memberN.size()) ? memberN.at(pos) : 1.0;
        }
    };

    struct Target
    {
        TargetKind kind = TargetKind::StabilityCenter;
        Element* element = nullptr;     ///< Beam targets: element to measure at; null for StabilityCenter.
        double targetSi = 0;            ///< Beam radius target (SI, meters); unused for Astigmatism/StabilityCenter.
        double weight = 1.0;
        double currentSi = 0;           ///< Value measured at the last evaluation (display only).
        double contribution = 0;        ///< Merit contribution of the last evaluation (display only).

        static QString kindName(TargetKind kind);
        QString displayName() const;
    };

    /// Report of one standard-mirror snap + retune pass (see
    /// snapAndRetune). The three merits let the user judge the price of
    /// using stock mirrors: meritContinuous <= meritSnappedTuned <=
    /// meritSnappedRaw (up to solver tolerance).
    struct SnapReport
    {
        bool performed = false;   ///< A snap pass ran (even if it fell back).
        bool fellBack = false;    ///< Every snapped combination was unstable: kept the continuous optimum.
        double meritContinuous = 0; ///< Merit of the continuous optimum before snapping.
        double meritSnappedRaw = 0; ///< Merit of the chosen snapped combination before retuning the arms.
        double meritSnappedTuned = 0; ///< Merit of the chosen combination after retuning the arms.
        QString warning;          ///< Non-empty when the snap was skipped or fell back.
    };

    struct RunResult
    {
        QVector<double> bestValuesSi;   ///< Best parameter values (SI, one per variable).
        double bestMerit = 0;
        int iterations = 0;
        int evaluations = 0;
        bool converged = false;
        bool stopped = false;
        bool budgetExceeded = false;    ///< Stopped early: evaluation budget exhausted.
        SnapReport snap;                ///< Standard-mirror snap report (performed == false when snap was not run).
    };

    /// Curvature κ = 1/R in SI (1/m).
    static double kappaFromR(double rSi) { return 1.0 / rSi; }

    /// R in SI (m) for a curvature κ in SI (1/m). |κ| at or below the
    /// flat dead zone returns FLAT_MIRROR_R_SI instead of ±∞.
    static double rFromKappa(double kappaSi);

    /// Nearest standard radius to rStarSi, measured in κ space
    /// (|κ_std - κ*|). A library entry of 0 means a flat mirror
    /// (κ = 0). Returns FLAT_MIRROR_R_SI when the nearest entry is flat,
    /// and 0 when the library is empty.
    static double snapRadiusKappa(double rStarSi, const QVector<double>& librarySi);

    /// Default standard-mirror library (SI, meters): ±100/±150/±200/
    /// ±300/±500 mm and flat (0). Matches the design document.
    static QVector<double> defaultSnapLibrary();

    /// The element's refractive index parameter ("n") when the element is
    /// a range element (free space, plate, crystal, ...), else nullptr.
    /// Free space has n = 1; a medium element carries its own n.
    static Z::Parameter* refractiveIndexParam(Element* elem);

    /// Equivalent repetition rate (Hz) of a fixed single-pass optical
    /// path: c / (2 * OPL) for a standing-wave cavity, c / OPL for a ring
    /// cavity, 0 when the trip type has no repetition rate. OPL <= 0
    /// returns 0.
    static double repetitionRateHz(double oplSi, TripType tripType);

public:
    explicit OptimizerFunction(Schema* schema);
    ~OptimizerFunction() override;

    QVector<Variable>& variables() { return _vars; }
    const QVector<Variable>& variables() const { return _vars; }
    QVector<Target>& targets() { return _targets; }
    const QVector<Target>& targets() const { return _targets; }
    QVector<LengthGroup>& lengthGroups() { return _groups; }
    const QVector<LengthGroup>& lengthGroups() const { return _groups; }

    /// Standard-mirror library used by snapAndRetune (radii in SI, 0
    /// means a flat mirror). Defaults to defaultSnapLibrary().
    const QVector<double>& snapLibrary() const { return _snapLibrarySi; }
    void setSnapLibrary(const QVector<double>& librarySi) { _snapLibrarySi = librarySi; }

    /// Validates one length group; returns an error message or empty string.
    /// The same rules are enforced by the UI when a group is created and by
    /// validate() at run entry. `skipGroupIndex` excludes one stored group
    /// from the overlap check (used when the UI validates an edited
    /// replacement for the group at that index); -1 checks against all.
    QString validateGroup(const LengthGroup& group, int skipGroupIndex = -1) const;

    /// True when the variable is the dependent of some enabled group
    /// (i.e. it is not a free search dimension).
    bool isGroupDependent(int varIndex) const;

    /// Index of the group's dependent variable (last enabled member), or -1
    /// when the group has no enabled member. Defensive: returns -1 for
    /// out-of-range member indices or null parameters.
    int dependentVarIndex(const LengthGroup& group) const;

    /// True when the variable may join a length group: continuous mode,
    /// linear dimension, and not a curvature R or focal length F.
    static bool isLengthGroupEligible(const Variable& v);

    /// Drops every group containing the variable at `index` and shifts
    /// member indices above it down by one. Must be called when a variable
    /// is removed from the table, otherwise group member indices dangle.
    void onVariableRemoved(int index);

    bool hasResult() const { return _hasResult; }
    const RunResult& lastResult() const { return _last; }

    /// Validates the current variables/targets; returns an error message or empty string.
    QString validate() const;

    /// Evaluates the merit function for the given parameter values (SI, one
    /// per variable, in variable-table order). The slot of a
    /// group-dependent variable is ignored: its value is recomputed from
    /// the group's fixed total. Safe to call outside run(): a temporary
    /// evaluation session is created if needed.
    double evaluate(const QVector<double>& valuesSi);

    /// Runs the optimization. On return, schema parameters are restored to
    /// their pre-run values; use apply() to keep the result or revert() to
    /// restore them explicitly (e.g. after apply()).
    /// onProgress(merit) is called after every evaluation, if given.
    RunResult run(int maxIter, const bool* stopFlag, std::function<void(double)> onProgress = {});

    /// Standard-mirror snap + arm retune, run after a successful run():
    /// every continuous curvature variable is snapped to one of its two
    /// κ-nearest standard radii, all 2^m combinations are enumerated,
    /// each combination is retuned (arm lengths only, same length-group /
    /// optical-path constraints, Nelder-Mead from the continuous optimum)
    /// and the combination with the smallest tuned merit wins. When the
    /// win is stable, _last is updated to the snapped values (apply()
    /// then applies them) and the returned report carries the three
    /// merits; when every combination is unstable, _last is left alone
    /// and the report says so (fellBack). Requires a previous run() with
    /// a stable result. No-op (with a warning) when there is no result,
    /// no curvature variable, or an empty library.
    SnapReport snapAndRetune(int maxIter, const bool* stopFlag,
                             std::function<void(double)> onProgress = {});

    /// Writes the best values found by run() into the schema parameters.
    void apply();

    /// Restores the parameter values from before the run().
    void revert();

private:
    struct OptimizationSession;
    struct TargetCalc;

    /// RAII guard for the evaluation session: endSession() (which
    /// restores every touched parameter, dependents included, from the
    /// backups taken in beginSession()) runs when the guard goes out of
    /// scope, so an early return or an exception inside run() or
    /// snapAndRetune() can no longer leave the schema parameters
    /// modified. endSession() itself is idempotent, so calling it
    /// explicitly as well is harmless.
    struct SessionGuard
    {
        OptimizerFunction* func = nullptr;
        ~SessionGuard();
    };

    QVector<Variable> _vars;
    QVector<Target> _targets;
    QVector<LengthGroup> _groups;
    QVector<double> _snapLibrarySi = defaultSnapLibrary();
    RunResult _last;
    bool _hasResult = false;
    std::unique_ptr<OptimizationSession> _session;

    void beginSession();
    void endSession();
    double evaluateInternal(const QVector<double>& valuesSi);
    /// Writes the dependent values of all enabled groups into `valuesSi`
    /// (one entry per variable, in variable-table order). Returns false
    /// when some dependent value falls outside its [minSi, maxSi] range,
    /// setting `penalty` to the group penalty (largest violation wins).
    /// Disabled group members are read from their current schema values,
    /// not from `valuesSi`. Invalid groups (bad indices, null parameters,
    /// discrete members) are skipped defensively; validateGroup() is the
    /// user-facing gate that rejects them at run entry.
    bool resolveGroupDependents(QVector<double>& valuesSi, double& penalty) const;
    double beamRadiusAt(Element* elem, Z::WorkPlane plane);
    void resetTargetCurrents();
    double normValue(int varIndex, double valueSi) const;
    double denormValue(int varIndex, double x01) const;
    /// κ interval [kMin, kMax] (SI, 1/m) of a Curvature-mapped variable,
    /// derived from its R bounds [minSi, maxSi] (same sign, never
    /// crossing zero). The magnitude is set by the smallest |R|.
    void kappaBounds(int varIndex, double& kMin, double& kMax) const;
    /// Normalized Euclidean distance between two points in the free
    /// continuous space (equal weight per dimension; the space is already
    /// scaled to [0,1] per variable). Used to de-duplicate multi-start
    /// points.
    static double normalizedDistance(const std::vector<double>& a, const std::vector<double>& b);
    /// Normalized Euclidean distance of a parameter set from the pre-run
    /// values (one unit per variable range). Used as a tie-break: among
    /// points with (nearly) equal merit, the closest to the start wins,
    /// i.e. the optimizer changes the cavity as little as possible.
    double distanceFromStart(const QVector<double>& valuesSi) const;
    QVector<QVector<double>> discreteCombos() const;
    /// Deterministic global sampling of the continuous space: 12 Halton
    /// points plus 12 fixed-seed mt19937_64 points (see MULTISTART_SEED).
    /// Stops early when the shared prescreen budget (PRESCREEN_BUDGET,
    /// counted in `prescreenEvals` across all discrete combinations) is
    /// exhausted. Returns the stable points (merit < UNSTABLE_BASE)
    /// sorted by merit and de-duplicated (minimum normalized separation
    /// MULTISTART_MIN_SEPARATION), at most MAX_MULTISTART_POINTS of them;
    /// `bestMerit` is the best merit over ALL sampled points (stable or
    /// not, +inf when nothing was sampled). An empty return means no
    /// stable start was found in the sampled points.
    std::vector<std::vector<double>> prescreenStableStarts(
        const QVector<double>& baseValuesSi, const QVector<int>& contIdx,
        int& prescreenEvals, double& bestMerit);
    RunResult solveCombo(const QVector<double>& baseValuesSi, const QVector<int>& contIdx,
                         int maxIter, const bool* stopFlag,
                         const std::function<void(double)>& onProgress,
                         int& totalEvals, int& totalIters,
                         std::vector<double>& prescreenBestX, double& prescreenBestMerit,
                         int& prescreenEvals, int nmEvalBudget);
    RunResult runNelderMead(const QVector<double>& baseValuesSi, const QVector<int>& contIdx,
                            const std::vector<double>& x0,
                            int maxIter, const bool* stopFlag,
                            const std::function<void(double)>& onProgress,
                            int& totalEvals, int& totalIters,
                            int evalCeiling = -1);
    /// The two library radii nearest to rStarSi in κ space (up to two
    /// entries; fewer when the library is smaller). A library entry of 0
    /// means a flat mirror and is returned as FLAT_MIRROR_R_SI.
    static QVector<double> nearestTwoKappa(double rStarSi, const QVector<double>& librarySi);
};

#endif // OPTIMIZER_FUNCTION_H
