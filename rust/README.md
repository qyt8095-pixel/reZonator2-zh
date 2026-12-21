# reZonator 的 Rust 计算库与命令行工具

以下命令均在仓库根目录执行。安装 [稳定版 Rust](https://rustup.rs/) 即可运行命令行工具。桌面程序的构建步骤见[构建说明](../docs/build.md)。

```sh
cargo build --locked --release --manifest-path rust/Cargo.toml
rust/target/release/rezonator bin/examples/spherical_symm.rez
rust/target/release/rezonator bin/examples/singlet.rez 1
```

Windows 下可执行文件名为 `rezonator.exe`。第二个参数是参考元件的序号，从 1 开始，仅计入启用的元件。驻波腔和环形腔默认选第一个元件，单程系统默认选最后一个元件。计算位置为完整元件之后。

## 读取结果

程序分别输出子午面 T 和弧矢面 S 的 ABCD 矩阵、光束半径、波前曲率半径和半发散角。长度单位是米，角度单位是弧度。谐振腔还输出稳定参数 `g = (A + D) / 2`，稳定条件为 `-1 < Re(g) < 1`。

在上面的对称腔示例中，两平面的 g 均约为 −0.28，光束半径约为 180.72 µm，波前曲率半径约为 −50 mm。单透镜示例选择第一个元件时，两个平面的光束半径分别为 100 和 200 µm。平面波前的曲率半径显示为 `inf`，不稳定腔可能输出 `NaN`。

## 文件与计算范围

- 读取 JSON 格式的 `.rez` 文件，兼容 2.0 版厚透镜和球面界面的旧曲率符号。命令行只读文件，按保存时的数值计算，不重新求值参数表达式、全局链接或脚本。
- 支持驻波、环形和单程系统。单程计算使用活动泵浦，支持 Waist、Front、RayVector、TwoSections、Complex 和 InvComplex。
- `ElemFormula` 需要 Python 运行环境。命令行会报告该元件的标签和类型并返回失败状态。例如 `bin/examples/lens_vs_formula.rez` 需使用桌面程序。旧版 `.she` 文件、元件内部的分段计算、编辑、绘图及优化工具也请使用桌面程序。

## 代码结构与验证

- `src/lib.rs`、`src/grin.rs` 和 `src/trip.rs` 处理矩阵、光束、梯度折射率和往返路径。桌面程序通过 `src/ffi.rs` 与 [RustOptics.h](../src/core/RustOptics.h) 传递按值复制的 C 兼容结构体。
- `schema::analyze` 返回 T、S 两个平面的结果。Rust 接口 `schema::analyze_at` 的参考元件下标从 0 开始。文件解析、元件矩阵和泵浦读入代码供命令行使用。桌面程序仍由 C++ 管理光路文档、元件对象、脚本和 Qt 界面。
- 回归测试使用仓库中的 `bin/examples` 和 `bin/test_files`。数值基准取自原版 AbcdCalculator、GrinCalculator 和 PumpCalculator 的测试。

```sh
cd rust
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```
