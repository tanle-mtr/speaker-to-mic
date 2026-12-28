# SpeakerToMic 自研虚拟麦克风驱动（Rust / PortCls WaveRT）

本目录是 SpeakerToMic 自带的 Windows 内核音频驱动与配套用户态接口，**不依赖 VB-Cable 或任何第三方预编译驱动**。

- 驱动形态：Windows WDM PortCls / WaveRT 音频微型端口（miniport）驱动，源码使用 **Rust** 编写，链接 WDK 的 `portcls.lib`。
- 输出设备：注册一个系统级捕获端点（虚拟麦克风），名称标识为 **SpeakerToMic**。
- 工作方式：用户态主程序通过共享环形缓冲区把采集到的系统回环 / 指定应用音频直接写入该麦克风端点，由 Windows 音频引擎分发给选择该麦克风的软件。
- 构建产物：由 GitHub Actions 使用 NuGet 官方 WDK `10.0.26100.6584` + `cargo-wdk` 在云端编译为 `stmic_driver.sys` / `stmic_driver.inf` / `stmic_driver.cat`，并用本项目专属测试代码签名证书（私钥仅存 GitHub Secrets）签名。

## 关于代码来源与许可证（重要、如实说明）

Windows 内核音频驱动必须遵循微软 PortCls / Kernel Streaming 框架模型。本驱动的内核 PortCls 适配层与 WaveRT 逻辑基于微软官方 `simpleaudiosample` 参考模型的纯 Rust 移植版本（开源项目 **hostmic**，作者 the hostmic contributors）引入并在本仓库内独立维护、重命名为 SpeakerToMic 专属品牌、GUID 与 INF。

遵循上游许可证要求：

- `driver/`、`driver-core/` 目录下的代码保持 **MS-PL (Microsoft Public License)**，完整许可证文本见 `LICENSES/MS-PL.txt`，原始说明见 `LICENSE.upstream.md`，所有源文件保留原始版权头与版权声明。
- `abi/`、`host/`、`hostmic-sys/` 等其余目录代码为 **MIT OR Apache-2.0**，见 `LICENSES/MIT.txt`、`LICENSES/Apache-2.0.txt`。
- 根目录主程序（GUI、WASAPI 采集、路由逻辑）许可证见仓库根 `LICENSE`（MITNC-1.1）。

关于「纯 Rust」的说明：驱动 PortCls/WaveRT 控制与音频流逻辑、用户态接口、构建脚本均为 Rust；仅 `hostmic-sys/c/map_user.c` 中保留了一个约 30 行的结构化异常处理（SEH `__try/__except`）包装函数，用于安全调用内核 `MmMapLockedPagesSpecifyCache`——因为 Rust 语言本身不支持 SEH 语法，这是 Windows 内核开发的硬性语言限制。

## 驱动签名与 Windows 加载要求

Windows 强制要求内核驱动签名：

1. **自研测试签名（默认发布方式）**：驱动由本项目专属测试证书签名，未经过微软 WHCP/HLK 认证。要在 Windows 10/11 上加载，需要：
   - 在系统中导入 `SpeakerToMicDriver.cer`（软件「虚拟麦克风」页安装时自动以管理员权限导入 `Root` 与 `TrustedPublisher`）；
   - 开启测试签名：`bcdedit /set testsigning on`；
   - 在固件（UEFI）设置中关闭 **Secure Boot（安全启动）**，并重启电脑；
   - 若系统开启了 BitLocker，请先备份恢复密钥或暂停 BitLocker 再关闭 Secure Boot，避免触发恢复模式。
2. **正式微软签名（未包含在本项目内）**：若要在未开启测试签名的普通用户电脑上直接加载，需使用 EV 代码签名证书并经微软 Partner Center / WHCP（HLK）签名 `.cat`。软件对驱动签名的处理完全交给 Windows 系统裁决，不尝试任何绕过签名的手段。

## 本地构建驱动（可选，通常在 GitHub Actions 完成）

在开启 eWDK / 安装了 WDK `10.0.26100` 与 LLVM 的 Windows 环境下，在本目录（`driver/`）执行：

```powershell
cargo install cargo-wdk --version 0.2.0 --locked
cargo wdk build --profile release
```

产物位于 `driver/target/release/stmic_driver_package/`。
