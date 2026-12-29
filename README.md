# SpeakerToMic

<p align="center"><img src="assets/app-icon-256.png" width="128" alt="SpeakerToMic Icon"/></p>

把 Windows **系统正在播放的声音**，或**指定某一个应用的声音**，通过**软件内置的自研 Rust 内核驱动**转发为一个真实的**虚拟麦克风**。不依赖、不安装 VB-Cable 或任何第三方虚拟声卡驱动。Rust 重写版，UI 由 [M3E Canvas](https://github.com/lnkiai/m3e-canvas) 按 Material 3 Expressive 规范设计。

> 安装并加载自研驱动后，在会议 / 直播 / 语音房软件里把麦克风选为 **SpeakerToMic**（系统录音设备列表中带 SpeakerToMic 字样的端点），对方即可听到你电脑播放的音乐、视频、游戏声或某个指定应用的声音（默认不混入你本人说话）。

## 核心能力

- **纯自研 Rust 内核驱动（`stmic_driver.sys`）**：基于 Windows PortCls / WaveRT 音频微型端口模型，源码位于仓库 `driver/` 目录，由本项目的 GitHub Actions 在云端用官方 WDK 编译签名，不从外部下载任何驱动二进制。
- **直写式低延迟喂流**：内核驱动直接暴露系统级捕获端点（麦克风），用户态通过共享环形缓冲把声音直接写入驱动，省去"虚拟扬声器再转麦克风"的中间一跳。
- **指定应用录音**：使用 Windows `PROCESS_LOOPBACK` 只采集某个进程（如 `chrome.exe`、`msedge.exe`）播放的声音，不影响系统其他音频。
- **软件内一键安装自研驱动（内置驱动包，离线可用）**：已签名的自研驱动包（`assets/stmic_driver.zip`，约 39 KB）直接编译进 exe，在「虚拟麦」页点击一键安装即可释放、导入本项目测试证书并用 `pnputil` 安装，无需联网；也支持手动选择本地驱动包。自动检测测试签名状态，支持一键开启测试签名并重启。
- **应用内更新**：启动时自动检查 GitHub Releases，发现新版本后下载 exe、自动替换并重启。
- **图形控制台**：6 屏 Material 3 Expressive 界面（控制台 / 音频路由 / 应用音源 / 虚拟麦克风 / 运行日志 / 设置），支持浅色/深色主题，保留 `--headless` 后台常驻模式。

## 工作原理

```text
                          ┌─ 系统默认扬声器播放流 ──► 物理扬声器（不受影响）
                          │
                          ├─ WASAPI loopback（只读旁听）──┐
  指定应用播放流 ──► PROCESS_LOOPBACK（按 PID）──────────┤
                                                          ▼
                                                  SpeakerToMic (Rust)
                                                          │ 共享环形缓冲直写 (MMCSS 实时线程)
                                                          ▼
                                    stmic_driver.sys（自研 PortCls / WaveRT 内核驱动）
                                                          │
                                                          ▼
                                    SpeakerToMic 麦克风端点 ←── 会议 / 直播软件选它当麦克风
```

采集端使用 WASAPI 只读回环（共享模式，不占用/不改道物理扬声器），按设备名匹配（不依赖设备索引），约 256 ms 自适应缓冲与 ±1.5% 时钟漂移重采样，单实例互斥、异常自动重连。

## 首次使用：安装自研驱动（重要）

Windows 的硬性规则：**只有内核音频驱动才能在系统中创建"麦克风"设备**；而内核驱动必须有数字签名才能加载。本项目驱动由仓库源码编译并用项目专属测试证书签名，因此首次使用分两步（软件内都有对应按钮）：

1. **开启测试签名 + 关闭 Secure Boot（仅自签驱动首次需要）**：
   - 确保电脑的 UEFI/BIOS 中 **Secure Boot（安全启动）处于关闭状态**（若开启了 BitLocker，请先备份恢复密钥并暂停 BitLocker）。
   - 在软件「虚拟麦」页点击 **「开启测试签名并重启电脑」**（或在管理员终端执行 `bcdedit /set testsigning on` 后重启）。桌面右下角出现"测试模式"字样即正常。
2. **安装驱动包**：
   - 在软件「虚拟麦」页点击 **「一键安装内置自研驱动」**（驱动包已内置，全程离线），在 UAC 弹窗确认管理员权限。
   - 软件会自动完成证书导入与 `pnputil` 安装，看到「自研驱动已就绪」即成功。
3. **使用**：
   - 保持 SpeakerToMic 运行（或开启转发），在会议/直播软件的麦克风列表选择 **SpeakerToMic**。
   - 如需在普通未开启测试签名的电脑上免测试模式使用，需要自行申请 EV 证书并经微软 Partner Center / WHCP (HLK) 给驱动签名，或继续使用 VB-Cable（本项目已不再内置）。

## 图形界面

| 屏幕 | 功能 |
| --- | --- |
| 控制台 | 转发总开关、状态与设备信息、增益滑块、实时电平/缓冲水位、重新连接 |
| 音频路由 | 音源模式（系统 / 指定应用 / 指定设备）、虚拟麦克风写入端、静音重启阈值 |
| 应用音源 | 进程列表与搜索，标注活跃音频会话，一键选中仅采集该应用 |
| 虚拟麦克风 | 已安装端点列表、一键创建虚拟麦克风设备、选择本地安装程序、刷新 |
| 运行日志 | 回调 / 欠载 / 积压统计、实时日志、清空与导出 |
| 设置 | 浅色/深色主题、开机自启、后台常驻、应用内更新 |

启动第二个实例会自动唤回已隐藏的窗口，不会重复写入虚拟声卡。

## 命令行参数

| 参数 | 默认 | 说明 |
| --- | --- | --- |
| `--gain <1.0>` | `1.0` | 转发音量增益（0.1–3.0） |
| `--source-mode <模式>` | `system` | 音源模式：`system` / `process` / `device` |
| `--process <PID>` | — | 仅转发指定进程的声音（自动切换到 `process` 模式） |
| `--source <设备名>` | 跟随默认输出 | 指定采集的播放设备名（模糊匹配） |
| `--silence-restart <秒>` | `0` | 静音超过该秒数重启采集流（0=关闭） |
| `--headless` | 关 | 后台常驻，不显示窗口 |
| `--no-update-check` | 关 | 启动时跳过检查更新 |

示例：

```powershell
SpeakerToMic.exe --gain 1.2 --headless
SpeakerToMic.exe --process 4820
```

## 设置开机自启（任务计划程序）

可在「设置」页直接打开「开机自启」开关，或手动执行：

```powershell
$exe = "C:\路径\SpeakerToMic.exe"
$action  = New-ScheduledTaskAction -Execute $exe -Argument "--headless"
$trigger  = New-ScheduledTaskTrigger -AtLogOn
$settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit (New-TimeSpan -Seconds 0)
Register-ScheduledTask -TaskName "SpeakerToMic" -Action $action -Trigger $trigger -Settings $settings -Force
```

停用 / 恢复：

```powershell
Disable-ScheduledTask -TaskName SpeakerToMic
Enable-ScheduledTask  -TaskName SpeakerToMic
```

## UI 设计（M3E Canvas）

- 在线设计稿：[在 M3E Canvas 中打开](https://lnkiai.github.io/m3e-canvas/#docz=7VzrbxNZlv9XSiWtNCM54EcSgqX9ACy7i6ZRt5reng-rVlSxK0kJx-WtKocwLSQHSGwnduKGkIeTEBIIb2xDIHH8SKSZ_2TwvVX-5H9hde-tx62yy3Z6mOndEV8QZe6pOq97zu-cey4_s4qgRHg2yN6I8dxNXvpBvC6EWA87Jgn8OBtk_yhEw-ItmYG7meb2HjjaB3NHrVoeLiyoB1W1ugOelpo7BzC1CjNJUMiDyoq68lLN3ye_q9Vl5sfLA1e4sQjPaBt5uIgIQHZXq78Fy780yhXyY7PyHMwtNp8utWoZuFKEmdlGOdFcKYDUJqg612iFE_As2SgvkY-B-Tm4-RGulj4n7rIedlzippA8sUkxyrMeNhbhlHFRmmKD7C1-DP3ARXhF4f_A32aD7FgkjhYpkzwi-pkNc9JNNjjORWTew46JyuR1MczLbFCR4ryHDYlRReJkhQ2yssJFw5wUZj2sPMnF0BclMR4N8-iXcTGK19yWFX6K9bD8VGySk4U_8WHjTVOiIohRNsjyMzGJl2Vhmmfv6MzLbPC_f2aFMBtkJ8UpxF6UiASXXoDUIVgusR52hg16Pext_OctNujzj3g97CQbHPF6PWxUVND6RrlqkiCbrZ-ozypE8-rCIUzMfk7MgvpDkM4iE1ZynxOzTlWfPATJyufErFp7COY_wNLHRj3bqmXA8SFczjVONmGiCmoJMHeAzHH6BmaP4MNso76FbHHHo0vBxcOCaInR3Dlo7v2iHRXVlfdEEl9guKcwzUQaLr4ijMKXu6C23KqliA82q-ta4Rnh9Tzth_oDfPAOrpwQt2nV0o3ykkNMML8B5vbVN8VWLaOV7mkLd8HeY3VzoVFeam5vIH6TWZAr2oWKxWRLJvI9wh2RyX_B31MmkFoDyQp89xRsvSRMmtsJHH3QTnPabkbN32eMTUi-0qplmol0o_wO5JYa1TliUK24b-49ouBWLaWdbqovF9XKC-aPl25c-u4aExHF2BgXutmqpW3ChPlpIUR5mkM_RKJB70hPieDTBPy0CI4-gEJaezqn5u933LytWoZs8EZ5UavXyWIrUjRfvQcLLxvVfbL_4WoJaeHKpcvfXGWuRWNxhTmvP30bV9Cj-qao3j22iRQRJyj7EF3CtX1wukakGRoc7C3Nzr66tQgKj-Haob5vqjtaYRd5EPVCM2jB8pz6qoK2QrGG9w3Fj8wrihC18VQ4UesFws0w_mzP7dzcW0d7tpaAWxUt-Rr75CzILYHlEiiXm6-q7VGxVUsho-zsM_8hKP8ZH2O-5yM8J_MyA44P0TsWXhIjwM1TmN0jnm74x08edkIS4zEqJE0MoKA0IHFCxBGGuBlBZoPsDOthBYWfcoSxgSg3zXrYm0IU_RLlpr8nb4hwY3yEDbKIKoRCYjQeiXjYaU4SOBxFx4VIBEdVhRvT34nXsRMSF5sUQqP8_1CvsWIk1jxZqcRxKjDWkP1BL9A3s7GAqJBeMIWTovHvpk_b3iEpQihCf0d3N2oN5QTmu4gXIFXLfIQPKShJeD0sUvDVmRiHU4qRkbgQShsyylQKNxb04b-IVIhVJC4qC3pukSNCGKcVtNZvrSXCui8NmEvNuOC-eNBcrO8496VD5lJKD52W37nzk7lvdH8b4yTibheH-_Q3QqH7myLGLsVil_FPhuYdiKeTV6Hf_HZ-OzgmZRWdoIeY45yLlASMkZzo82NBfd7BnqIaZIaw_IxCyUkDNeY8QydI5q_zD5j2YN9jIyIkwwb9IwghRXRI0y6LrHBKXHYIM-TvKQyhGwgRcKWLpD-Zm4bkPByDG-V3lvVCk3zo5mhIkMhO7MR8PBYTJWQWEglgJdeq5WkgAdNvEUjdeAk2H6tLRebPRwwBCK1ans5Bv_vx8sAltO9-j2K6eG2Km-ANfEdU5MPyor_72aBvkEr8OKX0BGQmwjHxNcnovUDMJsmyYHkdZFbRhzJp_ZdcloR8FOarFRII4adZEuzbLHhLUEKTdgsGfMM9LRgTb_HU3jNfY4bXWgK8WCRyI4fM3wWzW-Sxt_NhC1tAmla0kbUNTNqq5dFfckW4dtg43YaZWQMHgeXXWrFK7NtMJpub8-D4kCiwvSABcwfNtXdw7bCZXIArJ6bSGvX5RjnbTCRAsqK-XASV5c5qnOCEqEOJIyM9lahTGTpEgVE6U7qc5lBtEwwETMUQaEsUTQAuQi7rT0Dpvpa5BzY_Mt5zvr-s_TXxMHDO-xcEa8iGYHzo0V24AcKUTcTBwd5hC9Pqwapz6KJ5ZQgb_YYn33A7szFJnEDVloPVkd6sRvhpLKHOZkSI8pz0nfW6M5tleMjD3uKmbxt-bPjuwR789BrU97TTTVB5Drd3SZAgAYO4nrryCRyjgstRlJFHdbMAnyTVynPGPzTMTMmdzWakLJsihgZ7u6XEh8RolA9RNhuLK4oYpfFVMgtXS9rpY7i0b4VmiR-XeHnSFpUVMcpFLJONWJtYfbMIsgdkx4HjQz1e4a2Ktl5ZD3dG7PLQPIoxPjqgoxxXHhNpHeV5HCCwK3dEb_1AqQ4s6QDJjSVSbZg1ShustBgT4wrywHBX3rrAsc7J2uENw4H-cnWPVE28UndGlEvh2ydavc54Gfh2Fz03k1nt9DF5tsQeEyNKZ2PQ-ZtObCBz3JzLUjk7-wgUHjdOFhuVB3B1H_305_e-c0P_wmjJ183EXVBZaSazzWQSPjnqL4H7R2yKw5ibKoToLoa73gjV12Ko_2LI118x5DU9X--a_TPWQsR7zGLINzjURzlEE3Wphxx9OdOSknhrFDWNrHrI1SsdlVA_FukkH10GDV7oqw6yE3ZGE3QLsR0_f4G6hzAxJYbbmO9e99joDMSH_d9uHrP1aZmH7MWOqcEMEfZCkO6W4u1o7lCqMAT1R82dgw7_TPdS25sWtqhpD9TWuxv1U1R6Gk3NtiYlCeEIeC-_djQ3ydfN4wWW6qQmYXavUa58TmTa5ficyKIO3tEBel2qRDdrm7ufiFsQNtrQEjGNLMalkNOo_uGucMlB6WpWgmlwsdeuYrh2qK7swEepVi1tGV0mnYu-Da8d7TTzy53MfwYDpmlKZ9bNZUAu22bARjnbONnWPq02anlUjC6g7jQhVT_ugdqjTroOoRawQ9WB7hDdTuimabd6meoe6G_oT6suvQB6z9BL_LZFfSseLBdJexw8yzfKrx1CkMZ3q7bZqOW1QkGrFxvVQ7iwAIrHyMvNrrneJ8fnBhU65NlOV-i-vdWNh-UPcOch-VKjvtUoV3TV4UrDbccIET7atmWGvH0kKouUCuP_LvARGlbS5zLN9RRI1FCz5MWDVi3jZf6VITW7bdMowpT7lrGpXDuc006T5K1w6zVcOQSpkr5PH5VgtoB7AfjLRkHSqm3qtbKXpY3ZQTP20svQzHA_6U3mpvkuBUTjdBu8W0edDEdlg3smLu2wtsqLvKU5l1XrBZAqMSExOi5MnFPEqQg6MjAKs_b-ke24b0DiZb5bkQhn98CzLFEaXSTKCicpo5wD_XeqeBwfNPGZ2xfVwq6am7fgqmsO7V33dcWCdpvHYjJVI9Cngl2sjYi-lgj9lwj-L14inOVo5f9ajYC8xywR_CO-fkoEi6ZLheA45f5tKgTEKVUg-EcC_RUINF3n-sA8TO84y_Il6gPEg8xzktFVt5jvUSDYCE2Ag57tFoK5LfXjHsGyIIdHNZ7fZUKTkjjFn-NneOY8MyXz4Qn8QAFK49W9zGe0KTNpkMuqL0raaRJWn5EJBnNewRxTgE-S8OAlOdGAW2kSRxBSKW4jIOiCuJGsEUFWHCry-y373nZREfptwEf3aWXlGpnBMTRkE9-e9jE_zOCI34v7VNRYhh4B3VuFTgWpd49BskrGNLTiPnm1Dp5Wimj2QT_gyRAIoddE333_7ZWrN26MfvPtt99dvnTlD4w56QIycyD3BrzLmSdAbdMoRHp_V-ktT3CRPuC7OPyPkt5FgkBXCf5NkEOiFO4iwgW_z49E6HA86MZ5uwPaUJrpg8MjvaOo1ed2AyIgdYT744jb7v3x7rAHBwVjxsz9Y0lUj5HazxG5O9WR7i15gtjcakk1fx8--gi3KqT6I4G0bXOH-WkKDdETRe5aRTRfwVD_YCjwm4KhM_RW__5QCLmOiYQGfRf6QEIWSRcg5NY6_AdjIcQrBYUGfRf7gkI0WWckRObu0BGjvWaiZ_i-AB5CjNBjIpYA3eGQRdf97AkcfdAHElMlxse4tU9-9fhIxw4Q86MgKXEuwuDuye_xiA1px5ifbZQrtr7MmedH4ON8o3wC0wm4le7cqGnVNlHrwpAeDYEs5_BBMurv0KPYZNiyY6QOSTynOJ2rxwSIRTcwpkS7dSt6TXhTuyoc7ta9CIzQQ5JoltHSCSisw9VjIiPCUMeH2ounYGkRdSer-8S9wS_rcPtecyOHmkrVdaIiBJ37nD4l3Jt619t1uSU9z5NWaWpN23XR8qQoym1avthby5iuh5ZJYw9uvQVbJb23h0dVLOWOi5EwL42iE-ru2INWs_q8qlZOwVYFbhTBchGmF9FQEf4W8-NlrJ3RG7wSj43ODA_iwqNd24SdzhDBxEK0TgYv9NSJTthDKe2GOcuYQmDE28YwVoud26HuxwMGVa8Itt-ob4GlHTU3b_EoRMfFvjqZ5hmLI-ytvEfzwU_K7XGAjPXj6PGW3PYgA2OgkIGpnL6PiIMfH4Ll12A23z5MZY5n6GcApwW4cqymX6m5eXO4TjsqgpP75M5GX8HPpnMEGCggSQ9zu6scE31Fkv0jycH_L0jyTB24X4klsfeYYHJoKNAHmKRouqFJ--WE3wRKYk4pLDk0NNQXlrTRuYBJcn-iuABX330B0Ii_SM0rWZx2B40mXY-Iu_lYK92zxpPA8QHYToLtNWbI52dA-YVzhok6RxCjgiJKKPT2nFwCByWQqKkvimBpkfEa76Vnocgznk2t3QXlMuLi6AOJxqQU_1VTS8QlxRmH8gJ9mJlQGUkVP_QfNjuwFkAzomgBcsq4NM6F-CtiVOGEKC99I95iUfQJC3H5BzHGBv1e4_GyqCjiFPnFgCPv0qBQh9U80g3eRyBTwcOtaHiS0fsco4o4OiWEzkXECQa1KXNFDHxndSCAT7LRo_2mD9E-sYxWKIH6ozbIgrVj6xiZeh3ufnKNKUMRng4R7Udl-FqRMz6E-Qiv8KN66u-_bYQ_yc8gV-wGkfANprZvireiEZELd-8Y2XQj8wqVqOl7Tu5aQTRf83T_eXronzJP99UeutPmbGaKHh7p566QRdItQxtX9X6T3IxYpFLz8MX-rgbRZC6ZeXYZ7NdRyMN3CdsvD36BdI24wLeqHbx3T9YUldstEnj0Xkt_IJciz3BtRN8aHe6NoPOOT3P4nUvk5cx1TuElgYswAeaqeVGbac5l0arjxebaRzJ4pl-Jzsw2judAZhWNi-D5CbiabFQP2_IFko6LKyKedXAoxu_v6a40aZc7NuYdUXR8hM_g0ARd6kjN31c3qqD-SCvsgtSDRrUKFnbpUZm_SYnGhRvSPAG5LGp20VftGOv7mDs7F9ZtG5B60tx4phX3yT91VOIkz4Uj5oUOS4fd79c4KF1VSN2rRSrEcAGN_uRz2tqy-noNLD_FbaS5xum2-miD4Ia_UZFtIsZjYbMHZwoYGO658wldD6zrstv1_7lg1Px2LzBrqEZHpx3vG-OBzl_UpRJqqKVTqL-QW9LbdahBZF5Hpi8i9wlxvS5qs4MyU31DvQMntpClfFdohkV1qu_MR3k43Im9P0eGr5yf64jKuk14kfveWwm4WjLMg3albZuiph0yGTYteLbavKcbRrufh1tvEeI-mYNrL8gxJrkFB3JL2vN5dXNVv7Gj_5cJbaFvTIw7w95Qd5xMk7n48txBo7LEdL7U23fD7Pu4rKAqDMxvqOkUKsE63BhkzltDy9Z9k-vXfmC0QhksF7XiLPrhv64x6sp75nrgKnOFi05zMqMVTrTC7hkaXj_d-V8)
- 设计源文件：`design/speaker-to-mic.m3e-canvas.json`
- 由设计稿生成的中文实现提示词：`design/prompt.zh.md`
- 配色：Material 3 Expressive Blue（浅色 / 深色），字体与圆角沿用 M3 Expressive 规范

## UI 设计（M3E Canvas）

- 在线设计稿：[在 M3E Canvas 中打开](https://lnkiai.github.io/m3e-canvas/#docz=7VzrbxNZlv9XSiWtNCM54EcSgqX9ACy7i6ZRt5reng-rVlSxK0kJx-WtKocwLSQHSGwnduKGkIeTEBIIb2xDIHH8SKSZ_2TwvVX-5H9hde-tx62yy3Z6mOndEV8QZe6pOq97zu-cey4_s4qgRHg2yN6I8dxNXvpBvC6EWA87Jgn8OBtk_yhEw-ItmYG7meb2HjjaB3NHrVoeLiyoB1W1ugOelpo7BzC1CjNJUMiDyoq68lLN3ye_q9Vl5sfLA1e4sQjPaBt5uIgIQHZXq78Fy780yhXyY7PyHMwtNp8utWoZuFKEmdlGOdFcKYDUJqg612iFE_As2SgvkY-B-Tm4-RGulj4n7rIedlzippA8sUkxyrMeNhbhlHFRmmKD7C1-DP3ARXhF4f_A32aD7FgkjhYpkzwi-pkNc9JNNjjORWTew46JyuR1MczLbFCR4ryHDYlRReJkhQ2yssJFw5wUZj2sPMnF0BclMR4N8-iXcTGK19yWFX6K9bD8VGySk4U_8WHjTVOiIohRNsjyMzGJl2Vhmmfv6MzLbPC_f2aFMBtkJ8UpxF6UiASXXoDUIVgusR52hg16Pext_OctNujzj3g97CQbHPF6PWxUVND6RrlqkiCbrZ-ozypE8-rCIUzMfk7MgvpDkM4iE1ZynxOzTlWfPATJyufErFp7COY_wNLHRj3bqmXA8SFczjVONmGiCmoJMHeAzHH6BmaP4MNso76FbHHHo0vBxcOCaInR3Dlo7v2iHRXVlfdEEl9guKcwzUQaLr4ijMKXu6C23KqliA82q-ta4Rnh9Tzth_oDfPAOrpwQt2nV0o3ykkNMML8B5vbVN8VWLaOV7mkLd8HeY3VzoVFeam5vIH6TWZAr2oWKxWRLJvI9wh2RyX_B31MmkFoDyQp89xRsvSRMmtsJHH3QTnPabkbN32eMTUi-0qplmol0o_wO5JYa1TliUK24b-49ouBWLaWdbqovF9XKC-aPl25c-u4aExHF2BgXutmqpW3ChPlpIUR5mkM_RKJB70hPieDTBPy0CI4-gEJaezqn5u933LytWoZs8EZ5UavXyWIrUjRfvQcLLxvVfbL_4WoJaeHKpcvfXGWuRWNxhTmvP30bV9Cj-qao3j22iRQRJyj7EF3CtX1wukakGRoc7C3Nzr66tQgKj-Haob5vqjtaYRd5EPVCM2jB8pz6qoK2QrGG9w3Fj8wrihC18VQ4UesFws0w_mzP7dzcW0d7tpaAWxUt-Rr75CzILYHlEiiXm6-q7VGxVUsho-zsM_8hKP8ZH2O-5yM8J_MyA44P0TsWXhIjwM1TmN0jnm74x08edkIS4zEqJE0MoKA0IHFCxBGGuBlBZoPsDOthBYWfcoSxgSg3zXrYm0IU_RLlpr8nb4hwY3yEDbKIKoRCYjQeiXjYaU4SOBxFx4VIBEdVhRvT34nXsRMSF5sUQqP8_1CvsWIk1jxZqcRxKjDWkP1BL9A3s7GAqJBeMIWTovHvpk_b3iEpQihCf0d3N2oN5QTmu4gXIFXLfIQPKShJeD0sUvDVmRiHU4qRkbgQShsyylQKNxb04b-IVIhVJC4qC3pukSNCGKcVtNZvrSXCui8NmEvNuOC-eNBcrO8496VD5lJKD52W37nzk7lvdH8b4yTibheH-_Q3QqH7myLGLsVil_FPhuYdiKeTV6Hf_HZ-OzgmZRWdoIeY45yLlASMkZzo82NBfd7BnqIaZIaw_IxCyUkDNeY8QydI5q_zD5j2YN9jIyIkwwb9IwghRXRI0y6LrHBKXHYIM-TvKQyhGwgRcKWLpD-Zm4bkPByDG-V3lvVCk3zo5mhIkMhO7MR8PBYTJWQWEglgJdeq5WkgAdNvEUjdeAk2H6tLRebPRwwBCK1ans5Bv_vx8sAltO9-j2K6eG2Km-ANfEdU5MPyor_72aBvkEr8OKX0BGQmwjHxNcnovUDMJsmyYHkdZFbRhzJp_ZdcloR8FOarFRII4adZEuzbLHhLUEKTdgsGfMM9LRgTb_HU3jNfY4bXWgK8WCRyI4fM3wWzW-Sxt_NhC1tAmla0kbUNTNqq5dFfckW4dtg43YaZWQMHgeXXWrFK7NtMJpub8-D4kCiwvSABcwfNtXdw7bCZXIArJ6bSGvX5RjnbTCRAsqK-XASV5c5qnOCEqEOJIyM9lahTGTpEgVE6U7qc5lBtEwwETMUQaEsUTQAuQi7rT0Dpvpa5BzY_Mt5zvr-s_TXxMHDO-xcEa8iGYHzo0V24AcKUTcTBwd5hC9Pqwapz6KJ5ZQgb_YYn33A7szFJnEDVloPVkd6sRvhpLKHOZkSI8pz0nfW6M5tleMjD3uKmbxt-bPjuwR789BrU97TTTVB5Drd3SZAgAYO4nrryCRyjgstRlJFHdbMAnyTVynPGPzTMTMmdzWakLJsihgZ7u6XEh8RolA9RNhuLK4oYpfFVMgtXS9rpY7i0b4VmiR-XeHnSFpUVMcpFLJONWJtYfbMIsgdkx4HjQz1e4a2Ktl5ZD3dG7PLQPIoxPjqgoxxXHhNpHeV5HCCwK3dEb_1AqQ4s6QDJjSVSbZg1ShustBgT4wrywHBX3rrAsc7J2uENw4H-cnWPVE28UndGlEvh2ydavc54Gfh2Fz03k1nt9DF5tsQeEyNKZ2PQ-ZtObCBz3JzLUjk7-wgUHjdOFhuVB3B1H_305_e-c0P_wmjJ183EXVBZaSazzWQSPjnqL4H7R2yKw5ibKoToLoa73gjV12Ko_2LI118x5DU9X--a_TPWQsR7zGLINzjURzlEE3Wphxx9OdOSknhrFDWNrHrI1SsdlVA_FukkH10GDV7oqw6yE3ZGE3QLsR0_f4G6hzAxJYbbmO9e99joDMSH_d9uHrP1aZmH7MWOqcEMEfZCkO6W4u1o7lCqMAT1R82dgw7_TPdS25sWtqhpD9TWuxv1U1R6Gk3NtiYlCeEIeC-_djQ3ydfN4wWW6qQmYXavUa58TmTa5ficyKIO3tEBel2qRDdrm7ufiFsQNtrQEjGNLMalkNOo_uGucMlB6WpWgmlwsdeuYrh2qK7swEepVi1tGV0mnYu-Da8d7TTzy53MfwYDpmlKZ9bNZUAu22bARjnbONnWPq02anlUjC6g7jQhVT_ugdqjTroOoRawQ9WB7hDdTuimabd6meoe6G_oT6suvQB6z9BL_LZFfSseLBdJexw8yzfKrx1CkMZ3q7bZqOW1QkGrFxvVQ7iwAIrHyMvNrrneJ8fnBhU65NlOV-i-vdWNh-UPcOch-VKjvtUoV3TV4UrDbccIET7atmWGvH0kKouUCuP_LvARGlbS5zLN9RRI1FCz5MWDVi3jZf6VITW7bdMowpT7lrGpXDuc006T5K1w6zVcOQSpkr5PH5VgtoB7AfjLRkHSqm3qtbKXpY3ZQTP20svQzHA_6U3mpvkuBUTjdBu8W0edDEdlg3smLu2wtsqLvKU5l1XrBZAqMSExOi5MnFPEqQg6MjAKs_b-ke24b0DiZb5bkQhn98CzLFEaXSTKCicpo5wD_XeqeBwfNPGZ2xfVwq6am7fgqmsO7V33dcWCdpvHYjJVI9Cngl2sjYi-lgj9lwj-L14inOVo5f9ajYC8xywR_CO-fkoEi6ZLheA45f5tKgTEKVUg-EcC_RUINF3n-sA8TO84y_Il6gPEg8xzktFVt5jvUSDYCE2Ag57tFoK5LfXjHsGyIIdHNZ7fZUKTkjjFn-NneOY8MyXz4Qn8QAFK49W9zGe0KTNpkMuqL0raaRJWn5EJBnNewRxTgE-S8OAlOdGAW2kSRxBSKW4jIOiCuJGsEUFWHCry-y373nZREfptwEf3aWXlGpnBMTRkE9-e9jE_zOCI34v7VNRYhh4B3VuFTgWpd49BskrGNLTiPnm1Dp5Wimj2QT_gyRAIoddE333_7ZWrN26MfvPtt99dvnTlD4w56QIycyD3BrzLmSdAbdMoRHp_V-ktT3CRPuC7OPyPkt5FgkBXCf5NkEOiFO4iwgW_z49E6HA86MZ5uwPaUJrpg8MjvaOo1ed2AyIgdYT744jb7v3x7rAHBwVjxsz9Y0lUj5HazxG5O9WR7i15gtjcakk1fx8--gi3KqT6I4G0bXOH-WkKDdETRe5aRTRfwVD_YCjwm4KhM_RW__5QCLmOiYQGfRf6QEIWSRcg5NY6_AdjIcQrBYUGfRf7gkI0WWckRObu0BGjvWaiZ_i-AB5CjNBjIpYA3eGQRdf97AkcfdAHElMlxse4tU9-9fhIxw4Q86MgKXEuwuDuye_xiA1px5ifbZQrtr7MmedH4ON8o3wC0wm4le7cqGnVNlHrwpAeDYEs5_BBMurv0KPYZNiyY6QOSTynOJ2rxwSIRTcwpkS7dSt6TXhTuyoc7ta9CIzQQ5JoltHSCSisw9VjIiPCUMeH2ounYGkRdSer-8S9wS_rcPtecyOHmkrVdaIiBJ37nD4l3Jt619t1uSU9z5NWaWpN23XR8qQoym1avthby5iuh5ZJYw9uvQVbJb23h0dVLOWOi5EwL42iE-ru2INWs_q8qlZOwVYFbhTBchGmF9FQEf4W8-NlrJ3RG7wSj43ODA_iwqNd24SdzhDBxEK0TgYv9NSJTthDKe2GOcuYQmDE28YwVoud26HuxwMGVa8Itt-ob4GlHTU3b_EoRMfFvjqZ5hmLI-ytvEfzwU_K7XGAjPXj6PGW3PYgA2OgkIGpnL6PiIMfH4Ll12A23z5MZY5n6GcApwW4cqymX6m5eXO4TjsqgpP75M5GX8HPpnMEGCggSQ9zu6scE31Fkv0jycH_L0jyTB24X4klsfeYYHJoKNAHmKRouqFJ--WE3wRKYk4pLDk0NNQXlrTRuYBJcn-iuABX330B0Ii_SM0rWZx2B40mXY-Iu_lYK92zxpPA8QHYToLtNWbI52dA-YVzhok6RxCjgiJKKPT2nFwCByWQqKkvimBpkfEa76Vnocgznk2t3QXlMuLi6AOJxqQU_1VTS8QlxRmH8gJ9mJlQGUkVP_QfNjuwFkAzomgBcsq4NM6F-CtiVOGEKC99I95iUfQJC3H5BzHGBv1e4_GyqCjiFPnFgCPv0qBQh9U80g3eRyBTwcOtaHiS0fsco4o4OiWEzkXECQa1KXNFDHxndSCAT7LRo_2mD9E-sYxWKIH6ozbIgrVj6xiZeh3ufnKNKUMRng4R7Udl-FqRMz6E-Qiv8KN66u-_bYQ_yc8gV-wGkfANprZvireiEZELd-8Y2XQj8wqVqOl7Tu5aQTRf83T_eXronzJP99UeutPmbGaKHh7p566QRdItQxtX9X6T3IxYpFLz8MX-rgbRZC6ZeXYZ7NdRyMN3CdsvD36BdI24wLeqHbx3T9YUldstEnj0Xkt_IJciz3BtRN8aHe6NoPOOT3P4nUvk5cx1TuElgYswAeaqeVGbac5l0arjxebaRzJ4pl-Jzsw2judAZhWNi-D5CbiabFQP2_IFko6LKyKedXAoxu_v6a40aZc7NuYdUXR8hM_g0ARd6kjN31c3qqD-SCvsgtSDRrUKFnbpUZm_SYnGhRvSPAG5LGp20VftGOv7mDs7F9ZtG5B60tx4phX3yT91VOIkz4Uj5oUOS4fd79c4KF1VSN2rRSrEcAGN_uRz2tqy-noNLD_FbaS5xum2-miD4Ia_UZFtIsZjYbMHZwoYGO658wldD6zrstv1_7lg1Px2LzBrqEZHpx3vG-OBzl_UpRJqqKVTqL-QW9LbdahBZF5Hpi8i9wlxvS5qs4MyU31DvQMntpClfFdohkV1qu_MR3k43Im9P0eGr5yf64jKuk14kfveWwm4WjLMg3albZuiph0yGTYteLbavKcbRrufh1tvEeI-mYNrL8gxJrkFB3JL2vN5dXNVv7Gj_5cJbaFvTIw7w95Qd5xMk7n48txBo7LEdL7U23fD7Pu4rKAqDMxvqOkUKsE63BhkzltDy9Z9k-vXfmC0QhksF7XiLPrhv64x6sp75nrgKnOFi05zMqMVTrTC7hkaXj_d-V8)
- 设计源文件：`design/speaker-to-mic.m3e-canvas.json`
- 由设计稿生成的中文实现提示词：`design/prompt.zh.md`
- 软件图标：由 AI 生成并内嵌于 exe 资源与窗口（`assets/app-icon.png`）

## 常见问题

- **会议软件里找不到 SpeakerToMic 麦克风？** 确认「虚拟麦」页显示"自研驱动已就绪"；若显示测试签名未开启或设备未加载，先按指引开启 `testsigning`、关闭 Secure Boot 并重启，再安装一次驱动包。
- **对方听不到声音？** 确认 SpeakerToMic 主开关为开启，总开关开启后对方才会收到转发音频；可在「运行日志」页查看喂流与欠载统计。
- **想只转发某个软件的声音？** 打开「应用音源」，搜索进程名并点「选择」；如果该应用尚未播放声音，可先播放再刷新进程列表。
- **开启测试签名影响安全吗？** 测试签名允许加载测试证书签名的内核驱动，仅建议个人自用环境开启；如需恢复默认安全状态，执行 `bcdedit /set testsigning off` 并重启即可（关闭后自签驱动将无法加载）。
- **如何卸载自研驱动？** 管理员执行 `pnputil /enum-drivers` 找到 `stmic_driver.inf` 对应的 `oemXX.inf`，执行 `pnputil /delete-driver oemXX.inf /uninstall`。

## 许可证说明

- **主程序（GUI、音频引擎、安装与更新逻辑）**：根 `LICENSE` 中的 [MITNC-1.1](LICENSE)（MIT + No Capture License）。
- **内核驱动子工程（`driver/driver`、`driver/driver-core`）**：**MS-PL (Microsoft Public License)**，源自微软 PortCls `simpleaudiosample` 参考模型的 Rust 移植（上游开源项目 hostmic），完整许可证见 `driver/LICENSES/MS-PL.txt`，详细说明见 `driver/README.md`。其余驱动辅助 crate 为 MIT OR Apache-2.0。
