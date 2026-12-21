#ifndef OPTIMIZER_WINDOW_H
#define OPTIMIZER_WINDOW_H

#include "../core/Units.h"
#include "../io/ISchemaWindowStorable.h"
#include "../math/OptimizerFunction.h"
#include "../windows/SchemaWindows.h"
#include "../windows/RezonatorDialog.h"

#include <QTableWidget>

QT_BEGIN_NAMESPACE
class QCheckBox;
class QComboBox;
class QLabel;
class QLineEdit;
class QListWidget;
class QPushButton;
class QRadioButton;
class QSpinBox;
QT_END_NAMESPACE

namespace Ori {
namespace Widgets {
class StatusBar;
}}

class ElemAndParamSelector;
class ElemSelectorWidget;

/**
    Optimizer tool window: two editable tables (variables and merit targets)
    plus a bottom control bar (Start / Stop, max iterations, live Merit
    value, Apply / Revert). The calculation itself lives in OptimizerFunction.

    The "总长固定…" button next to the variable table opens a dialog that
    builds one fixed-total-length group (see OptimizerFunction::LengthGroup):
    pick length variables (e.g. d1.L … d4.L) and a fixed total; the last
    enabled member becomes the dependent variable and is recomputed as
    total minus the others on every evaluation and on Apply. The group is
    saved with the window in the .she file. The function layer supports
    several groups, but this window edits only the first one (others, if
    any, are preserved untouched).
*/
class OptimizerWindow : public SchemaMdiChild, public ISchemaWindowStorable
{
    Q_OBJECT

public:
    explicit OptimizerWindow(Schema* schema);
    ~OptimizerWindow() override;

    OptimizerFunction* function() const { return _function; }

    /// No initial setup dialog is needed: variables and targets are added
    /// inside the window, so the window can open with empty tables.
    bool configure() { return true; }

    QList<QMenu*> menus() override { return QList<QMenu*>() << _menu; }
    QString helpTopic() const override { return _function->helpTopic(); }

    // Implementation of SchemaListener
    void recalcRequired(Schema*) override { refreshCurrentValues(); }

    ElemDeletionReaction reactElemDeletion(const Elements& elems) override;

    // Implementation of ISchemaWindowStorable
    QString storableType() const override { return _function->alias(); }
    bool storableRead(const QJsonObject& root, Z::Report*) override;
    bool storableWrite(QJsonObject& root, Z::Report*) override;

public slots:
    void update();

private slots:
    void startOptimization();
    void stopOptimization();
    void applyResult();
    void revertResult();
    void snapAndRetune();
    void addVariable();
    void removeVariable();
    void addTarget();
    void removeTarget();
    void editLengthGroup();
    void onVariableCellChanged(int row, int col);
    void onTargetCellChanged(int row, int col);
    void onLengthUnitChanged(int index);

private:
    enum VarCols
    {
        VAR_COL_ENABLED,
        VAR_COL_PARAM,
        VAR_COL_MODE,
        VAR_COL_MIN,
        VAR_COL_MAX,
        VAR_COL_CURRENT,
        VAR_COL_RESULT,
        VAR_COLS_COUNT
    };

    enum TargetCols
    {
        TGT_COL_ELEM,
        TGT_COL_KIND,
        TGT_COL_VALUE,
        TGT_COL_WEIGHT,
        TGT_COL_CURRENT,
        TGT_COL_CONTRIB,
        TGT_COLS_COUNT
    };

    enum StatusPanels
    {
        STATUS_INFO,
        STATUS_PANELS_COUNT,
    };

    OptimizerFunction* _function;
    QTableWidget* _varTable;
    QTableWidget* _targetTable;
    QMenu* _menu = nullptr;
    QAction* _actnStart;
    QAction* _actnStop;
    QAction* _actnApply;
    QAction* _actnRevert;
    QPushButton* _btnStart;
    QPushButton* _btnStop;
    QPushButton* _btnApply;
    QPushButton* _btnRevert;
    QPushButton* _btnAddVar;
    QPushButton* _btnRemoveVar;
    QPushButton* _btnLengthGroup;
    QPushButton* _btnSnap;
    QLabel* _lengthGroupLabel;
    QPushButton* _btnAddTarget;
    QPushButton* _btnRemoveTarget;
    QSpinBox* _maxIter;
    QLabel* _meritLabel;
    QComboBox* _lengthUnitCombo;
    /// Display unit for all length quantities in this window (beam radius
    /// targets and measured values, length-dimension variables). Internal
    /// computation and stored values always stay in SI.
    Z::Unit _lengthUnit = Z::Units::mm();
    Ori::Widgets::StatusBar* _statusBar;
    bool _running = false;
    bool _stopFlag = false;
    bool _closeRequested = false;
    bool _updatingTables = false;

protected:
    // While a run is in progress, closing is delayed: the stop flag is set
    // and the window closes after the run finishes (see startOptimization).
    void closeEvent(QCloseEvent* event) override;

    void createActions();
    void createMenuBar();
    void createToolBar();
    void createStatusBar();
    void createContent();

    void rebuildVariableTable();
    void rebuildTargetTable();
    void refreshUnitLabels();
    void refreshCurrentValues();
    void refreshTargetResults();
    void refreshResultValues();
    void refreshLengthGroupLabel();
    void refreshButtons();
    void showResultSummary();
    void setControlsEnabled(bool enabled);

    /// Unit used to display a variable's values: the window's length unit
    /// for linear-dimension parameters, the parameter's own unit otherwise.
    Z::Unit displayUnit(Z::Unit paramUnit) const;

    int rowOfCellWidget(QWidget* w, QTableWidget* table) const;
    void onVariableModeChanged(QWidget* combo);
    void onTargetKindChanged(QWidget* combo);

    static QString formatSi(double valueSi, Z::Unit unit);
    static QString formatCandidates(const QVector<double>& candidatesSi, Z::Unit unit);
};

//------------------------------------------------------------------------------

/**
    Dialog for adding a new optimization variable:
    picks an element parameter, a mode (continuous range or discrete
    candidate list) and the bounds/candidates.
*/
class OptimizerVariableDlg : public RezonatorDialog
{
    Q_OBJECT

public:
    struct Result
    {
        Element* element = nullptr;
        Z::Parameter* param = nullptr;
        OptimizerFunction::VarMode mode = OptimizerFunction::VarMode::Continuous;
        OptimizerFunction::Mapping mapping = OptimizerFunction::Mapping::Linear;
        double minSi = 0;
        double maxSi = 0;
        QVector<double> candidatesSi;
    };

    explicit OptimizerVariableDlg(Schema* schema, Z::Unit lengthUnit);

    const Result& result() const { return _result; }

protected:
    QString helpTopic() const override { return OptimizerFunction::help_topic(); }

protected slots:
    void collect() override;

private slots:
    void modeChanged(int index);
    void guessBounds();

private:
    Schema* _schema;
    Result _result;
    Z::Unit _lengthUnit;
    ElemAndParamSelector* _elemSelector;
    QComboBox* _mode;
    QCheckBox* _kappaCheck;
    QLineEdit* _minEdit;
    QLineEdit* _maxEdit;
    QLineEdit* _candidatesEdit;
    QLabel* _unitLabel;

    void populate();
    void refreshKappaCheck();
};

//------------------------------------------------------------------------------

/**
    Dialog for adding a new merit target: picks a target element (not needed
    for the stability-center target), a metric, a target value and a weight.
*/
class OptimizerTargetDlg : public RezonatorDialog
{
    Q_OBJECT

public:
    struct Result
    {
        OptimizerFunction::TargetKind kind = OptimizerFunction::TargetKind::StabilityCenter;
        Element* element = nullptr;
        double targetSi = 0;
        double weight = 1.0;
    };

    explicit OptimizerTargetDlg(Schema* schema, Z::Unit lengthUnit);

    const Result& result() const { return _result; }

protected:
    QString helpTopic() const override { return OptimizerFunction::help_topic(); }

protected slots:
    void collect() override;

private slots:
    void kindChanged(int index);

private:
    Result _result;
    Z::Unit _lengthUnit;
    ElemSelectorWidget* _elemSelector;
    QComboBox* _kind;
    QLineEdit* _targetEdit;
    QLineEdit* _weightEdit;
};

//------------------------------------------------------------------------------

/**
    Dialog for building (or clearing) the fixed-total-length group:
    a checklist of the eligible length variables plus the fixed total.

    The total defaults to the sum of the checked members' current values
    and is recomputed when the selection changes, until the user edits it
    by hand. On accept the group is validated with
    OptimizerFunction::validateGroup(); an invalid group keeps the dialog
    open with a warning instead of being silently accepted.

    Two kinds: geometric (fixed physical total length) and optical
    (fixed total optical path, i.e. fixed repetition rate). For the
    optical kind every member carries a refractive index n (defaulted
    from the element's own "n" parameter, 1.0 for free space, editable
    per member), the total is the optical path, and the dialog shows the
    equivalent repetition rate.
*/
class OptimizerLengthGroupDlg : public RezonatorDialog
{
    Q_OBJECT

public:
    struct Result
    {
        bool clear = false;                     ///< True: remove the group.
        OptimizerFunction::LengthGroup group;   ///< Valid when !clear.
    };

    explicit OptimizerLengthGroupDlg(OptimizerFunction* function, Z::Unit lengthUnit);

    const Result& result() const { return _result; }

protected:
    QString helpTopic() const override { return OptimizerFunction::help_topic(); }

protected slots:
    void collect() override;

private slots:
    void onSelectionChanged();
    void onTotalEdited();
    void onKindChanged();
    void onMemberSelected();
    void onMemberNEdited();
    void clearGroup();

private:
    OptimizerFunction* _function;
    Result _result;
    Z::Unit _lengthUnit;
    QListWidget* _memberList;
    QLineEdit* _totalEdit;
    QLabel* _totalLabel;
    QLabel* _hintLabel;
    QLabel* _repRateLabel;
    QRadioButton* _kindGeometric;
    QRadioButton* _kindOptical;
    QLineEdit* _memberNEdit;
    QLabel* _memberNLabel;
    bool _totalEdited = false;

    void refreshTotalFromSelection();
    void refreshKindWidgets();
    void refreshRepRateLabel();
};

//------------------------------------------------------------------------------

/**
    Dialog for the standard-mirror snap: edits the stock curvature
    library and runs the snap + arm retune pass on the last optimization
    result (see OptimizerFunction::snapAndRetune). The library is a
    comma-separated list of radii in mm; 0 (or "inf") means a flat
    mirror. The three merits (continuous optimum, snapped raw, snapped
    retuned) are shown after the run.
*/
class OptimizerSnapDlg : public RezonatorDialog
{
    Q_OBJECT

public:
    explicit OptimizerSnapDlg(OptimizerFunction* function, int maxIter, Z::Unit lengthUnit);

protected:
    QString helpTopic() const override { return OptimizerFunction::help_topic(); }

protected slots:
    void collect() override;

private slots:
    void runSnap();

private:
    OptimizerFunction* _function;
    int _maxIter;
    Z::Unit _lengthUnit;
    QLineEdit* _libraryEdit;
    QLabel* _resultLabel;
    QPushButton* _runBtn;
    bool _snapRan = false;

    static QString formatLibrary(const QVector<double>& librarySi, Z::Unit unit);
    static bool parseLibrary(const QString& text, Z::Unit unit, QVector<double>& librarySi);
};

#endif // OPTIMIZER_WINDOW_H
