# 编译 Rust 桌面版

安装 [rustup](https://rustup.rs/) 和稳定版 Rust，确保系统有本机链接器。Windows 可使用 Visual Studio Build Tools 的 MSVC 和 Windows SDK，macOS 可安装 Xcode Command Line Tools，Linux 可安装 GCC。图形模式需要支持 OpenGL 的显示环境，Linux 支持 X11 和 Wayland。

在仓库根目录执行以下命令。

```sh
cargo build --release --locked
cargo run --release --locked -- --gui bin/examples/ring.rez
```

生成的程序在 `target/release/rezonator`，Windows 文件名为 `rezonator.exe`。不带参数时打开中文桌面。程序优先使用系统中的微软雅黑、苹方、Noto Sans CJK 或文泉驿。Linux 上可安装 `fonts-noto-cjk`。如中文显示为方框，可设置环境变量 `REZONATOR_FONT` 指向本机含中文字形的 TTF 或 OTF 文件。

## 无桌面环境

```sh
cargo run --release --locked --no-default-features -- bin/examples/singlet.rez 1
```

用 `--no-default-features` 可跳过图形依赖。命令行计算失败会返回非零退出状态。

## 测试

```sh
cargo fmt --check
cargo clippy --release --locked --all-targets -- -D warnings
cargo test --release --locked
cargo test --locked --no-default-features
```

数值测试使用仓库内的示例和原版参考值。文件编辑测试在临时目录中检查保存、重载和元件引用。测试无需显示器。桌面交互仍需实际运行验证。

本分支在 Linux x86_64 上做过发布构建和虚拟显示器测试。Windows x64 交叉构建产物已在 Wine 10 下进行命令行和中文界面验证。尚未在原生 Windows 或 macOS 上运行。

## 交叉构建 Windows 版

安装 MinGW-w64 x86_64 工具链并将其加入 PATH。若发行版的链接器带有额外后缀，可将环境变量 `CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER` 设为其可执行文件名。

```sh
rustup target add x86_64-pc-windows-gnu
cargo build --release --locked --target x86_64-pc-windows-gnu
```

产物位于 `target/x86_64-pc-windows-gnu/release/rezonator.exe`。直接双击打开桌面版，或在命令行指定 `--gui bin/examples/ring.rez` 打开环形腔。
