# reZonator 中文版 · Rust

用 Rust 设计和分析激光谐振腔、环形腔与单程光学系统。桌面界面使用 egui、eframe 和 egui_plot，命令行和桌面程序共用计算库。构建和运行均不依赖 Qt、CMake、Python 或 Lua。

本分支源自 [orion-project/rezonator2](https://github.com/orion-project/rezonator2) 的中文汉化项目，保留原作者版权和 [GPL 许可](LICENSE)。[main 分支](https://github.com/qyt8095-pixel/reZonator2-zh/tree/main) 保留原版 Qt 程序。

![Rust 桌面版分析环形谐振腔](docs/rust-desktop.png)

## 快速开始

安装 [Rust 稳定版](https://rustup.rs/)，在仓库根目录运行以下命令。

```sh
cargo run --release --locked
```

点击「新建」选择模板，或用「打开」读取已有的 `.rez`。选择左侧元件，拖动数值或单击输入。上方显示参考位置的子午面 T、弧矢面 S 结果。双击曲线图恢复自动缩放。

- **设计光路**。内置 4 个模板、30 种可插入元件和 6 种泵浦模式。支持元件增删、排序、启停、撤销、重做和另存。
- **分析稳定性**。扫描一个参数查看稳定曲线，或用「二维稳定区」比较两个参数的组合。稳定条件为 `-1 < Re((A + D) / 2) < 1`。
- **调节光束**。绘制均匀区间的传播曲线，查看逐元件数据，导出 CSV。选择「扫描与优化」可指定目标半径和一个参数的搜索范围。
- **多参数优化**。同时搜索最多 12 个元件参数，支持离散候选、固定总长或光程，以及 T/S 半径、像散和稳定中心的加权目标。可取消、预览并应用。
- **使用命令行**。命令行可直接分析光路，适合批量运行和数值比对。

```sh
cargo run --release --locked -- --gui bin/examples/ring.rez
cargo run --release --locked -- bin/examples/spherical_symm.rez
```

## 与 Qt 版本的兼容性

支持仓库中 34 个 `.rez` 示例的矩阵计算。示例能完成计算并不代表全部数值和界面行为已与原版逐一比对。旧版 `.she`、任意 Python/Lua 脚本、自定义绘图窗口、多参考点联合优化、多个独立长度约束组和非均匀元件内部的连续传播仍需使用原版。保留的 `calc/`、`help/` 等历史资料可能涉及旧版功能，不参与 Cargo 构建。

详见 [构建与测试](docs/build.md) 和 [计算约定与文件兼容范围](rust/README.md)。
