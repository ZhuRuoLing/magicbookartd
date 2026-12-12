# MagicBook Art 14 的 ACPI 设备与 EC 字段

2026-12-12，HONOR `MRA-XXX`，主板 `MRA-XXX-PCB`，BIOS `3.05`。Linux 下最方便利用的是九个已经导出的温区。另有两路风扇遥测、触摸板和触摸屏的独立开关、开盖开机、充电加速，以及 EC 报给 Intel 热策略和荣耀 WMI 的同一组故障事件。

## 证据和读法

- **本次实测**取自 Linux 的 ACPI、WMI、thermal、power_supply、Intel DPTF 和 huawei-wmi 的 sysfs 节点。另通过 debugfs 补测了一次 WMI 音量上调，同步记录 evdev 和扬声器音量。Windows 侧只读检查了系统盘上的 INF、荣耀电脑管家程序和已有日志。
- **静态证据**来自原先位于仓库 `src/`、现存于本机回收站的 `dsdt.dat` 和 `ssdt1.dat` 至 `ssdt25.dat`。26 张表的 ACPI 校验和均通过，长度逐张匹配当前 sysfs，`ERAM` 声明与[原文](camera-acpi.md#ec-声明原文)一致。当前表内容限 root 读取，整套表未逐字节复核。`iasl -da` 在处理器对象上报重名，改用 `iasl -d` 逐表反编译，跨表调用按路径和参数核对。
- 下文的 **推测** 表示用途靠名称、布局、对应策略等推断。共 132 个具名字段，77 个找到直接 AML 引用。其余 55 个里，53 个只见声明，另两个 `PWRV`、`CPID` 有容易混淆的同名对象。计数只覆盖这 26 张表的具名引用，EC 自身固件、SMI 及按地址访问仍可能使用这些字段。
- 偏移均为十六进制，相对 `\_SB.PC00.LPCB.H_EC.ERAM`，点后为位号，位 0 最低。命令按 WMI 输入字节顺序书写，如 `02 02 2B`。返回位置从内层数据缓冲区的第 0 字节开始计数，通常第 0 字节是状态。Windows 地址用模块内 RVA，便于复核本机版本。

## ACPI 树上值得看的节点

| 路径（相对 `\_SB`） | 本机情况 |
| --- | --- |
| `IETM` → `CHRG`、`SEN1`…`SEN9` | Intel 热管理。管理器 `INTC1042` 和十个 `INTC1062` 的状态均为 15。Windows `oem22.inf` 匹配 Intel Innovation Platform Framework。温度源、策略和 EC 事件见下文。 |
| `PLDT` → `GDDV` | SSDT2 的 `PDatTabl` 带有两整套压缩热策略，SSDT15 的 `IETM.GDDV` 转调这里。 |
| `PC00.LPCB.H_EC` → `HWWD` | 独立的荣耀看门狗 `WDT0001`。Windows `oem23.inf` 匹配 Honor `WDTDrv.sys` 1.0.24.27，驱动中可见 `OWDT`、`CWDT`、`SWDT`、`FWDT`、`GHSW`。另有同级于 EC 的 Intel `LPCB.CWDT`（`INTC109D`）。 |
| `PC00.I2C0.TPL1`、`PC00.I2C1.TPD0` | 分别是 `FTSC1000` 触摸屏、`TOPS0102` 触摸板，均绑定 `i2c_hid_acpi`。两者的管家开关和屏幕亮度、音量手势都能追到 WMI。 |
| `PC00.I2C1.NFC` | 与触摸板共用总线的 `NTAG0001`，状态 15，Windows `oem37.inf` 匹配 `SpbNfcDriver`。[NTAG 调查](ntag-acpi.md) |
| `PC00.XHCI.RHUB.HS04.FCAM` | 磁吸摄像头的 `_PLD` 会随朝向变化。本机 `CAM0/1`、`LNK0`…`LNK5`、19 个 `INT3472` 节点状态均为 0。[摄像头实测](camera-acpi.md) |
| `PTID` | `INT340E` 状态 15。SSDT17 列出机壳、红外、内存、GNSS、MIPI 摄像头等名称，但 DSDT 的 `LPCB.TSDD` 只填 `TZ00._TMP` 一项，`PSDD` 原样返回模板，`OSDD` 返回空包。不能据名称统计传感器。 |
| `PC00.DOCK`、`SPI1/2.FPNT`、`I2C3.PA01`…`PA08` | `ABCD0000`（UID `SADDLESTRING`）、两个 `DUMY0000`、八个 `MCHP1930` 本次状态均为 0，按未启用的固件描述处理。 |

### 三个 WMI 节点

| 本次 Linux 编号 | ACPI 名与 UID | 用途 |
| --- | --- | --- |
| `PNP0C14:00` | `WFDE` / `DSarDev` | 方法 `2BC49DEF-7B15-4F05-8BB7-EE37B9547C0B`，事件 `A6FEA33E-DABF-46F5-BFC8-460D961BEC9F`。`WMDE` 方法 2 首次初始化共享值 `PDAT`，方法 3 及 `_WED(0xD0)` 读取它。 |
| `PNP0C14:01` | `WFTE` / `TestDev` | 方法 `1F13AB7F-6220-4210-8F8E-8BB5E71EE969`。其 `WMDE` 方法 1 更新同一个 `PDAT`，向 **WFDE** 发 `0xD0`。从这条路径只能确认两个节点互通。 |
| `PNP0C14:02` | `WMI1` / `HWMI` | 荣耀方法 `ABBC0F5B-8EA1-11D1-A000-C90629100000`（对象 `AA`），事件 `ABBC0F5C-8EA1-11D1-A000-C90629100000`（通知 `0xA0`）。`_WED` 直接返回 EC 侧共享的 `WMEN`。 |

SSDT16 的 `WMI1.WMAA` 从 `Arg2[0:2]` 取主、子命令。`Arg1=1` 的常规返回包包含 4 字节和 256 字节两个缓冲区。`Arg1=2` 另有 0x1020 字节的数据区，包括把请求转给 SMI 的 `06 23 / GLCF`，可对照[显示校准调查](display-factory-calibration.md)。固件里也有仅返回失败状态的分支，如 `GECV`、`SPFM`、`SFNS`、`WWST`。有些查询会写 EC，例如 `GBTM` 读两字节后还会清另一地址。

## 温度和风扇

### 九个温区、两种 WMI 温度查询

SSDT15 用 `_STR` 标明部位，`_TMP` 用 `SNID` 调 DSDT 的 `H_EC.DPTF.SNRD`。前八路以摄氏整度乘 10，最后一路直接读十分之一度的字。`C10K` 再加 2732。Linux 本次读数带有 0.05 °C 的换算尾差。表中 `GTMP` 是 `02 02` 的第三个输入字节，`GVNT` 是 `04 16` 的返回字节偏移，均为十六进制。

| Linux 温区 | 固件名称 | 本次 °C | 来源 | GTMP | GVNT |
| --- | --- | ---: | --- | --- | --- |
| SEN1 | CPU VR NTC，CPU 供电 | 39.05 | `24 TP04` | `2B` | `0A CPVN` |
| SEN2 | DDR NTC，内存 | 36.05 | `27 TP07` | `0B` | `07 DDRN` |
| SEN3 | CPU NTC，管家称 SoC NTC | 39.05 | `21 TP01` | `05` | `03 SOCN` |
| SEN4 | Charge NTC，充电电路 | 38.05 | `23 TP03` | `08` | `06 CHAN` |
| SEN5 | Ambient NTC，环境 | 21.05 | `28 TP08` | `0F` | `09 AMBN` |
| SEN6 | 3V/5V NTC，电源轨 | 28.05 | `25 TP05` | — | — |
| SEN7 | CPU OTP NTC | 38.05 | `26 TP06` | `2D` | `0C OPTN` |
| SEN8 | Type-C NTC | 26.05 | `22 TP02` | `07` | `05 TYPC` |
| SEN9 | VhingeTemp1 NTC，转轴温度通道 | 29.55 | `RDER(0x200217D4/D5)` 低、高字节 | `1F` | — |
| — | CPU 温度 `CPUD`，具体采样源待定 | — | `20 TP00` | `00` | `01 CPUD` |
| — | 电池内部温度 | — | `9A–9B BTEM` | `0E` | — |

`SEN9` 与 `TP09` 很容易混淆。前者走 EC 邮箱，`PowerPolicyPlugin.dll` 的 RVA `0x21A5D` 也构造了 `02 02 1F`。名称和管家的 `VCHingeTemp1` 提示可能是虚拟温度，物理探头位置未证实。`GTMP` 另有 `1E/23/25/26/27/28` 六组双字节通道。`GVNT` 的独显、GPU NTC、GDDR 和 GPU VR 槽在本机 AML 中固定填零。

Linux 上按温区名读取，编号随枚举顺序变化。下面同时列出温区名和毫摄氏度。

```sh
for zone in /sys/class/thermal/thermal_zone*; do
    paste "$zone/type" "$zone/temp"
done
```

### 五个 ACPI 风扇和两路 EC 遥测

SSDT21 的 `\_TZ.TZ00._AL0` 到 `_AL4` 分别列出 `FAN0` 到 `FAN4`。各电源资源开关经 `FNCL` 记录到 `VFN0`…`VFN4`，最后调用的 DSDT `LPCB.UPFS` 方法体为空。五个条目表示主动散热档位，无法由此得出实体风扇数。

- `02 08 / GFNS` 接受通道 0、1。返回 `[状态, 转速低, 转速高, 目标低, 目标高]`。实速来自 EC 内部 `0x20020A00/01`、`02/03`，目标来自 `04/05` 乘 100。`PerfCommonPlugin.dll` 的 `NoiseEventDealer::GetFan0TargetRPM`（RVA `0x2A470`）明确取第 3、4 字节合成目标 RPM。
- `04 17 / GFDT` 也接受 0、1，返回状态、控制位、脉宽、固定周期 100。管家有 `Fan0Duty/Fan1Duty` 两项。两路都经 `RDER`，本次没有直接采样转速或占空比。
- `TZ00` 常规路径调用 `LPCB.MXTP`，它恒返 `0x0BC2`。本次 `acpitz` 为 27.8 °C，同时 `x86_pkg_temp` 为 53 °C。看主板各部位的温度应选上表的 `SEN*`。

### 由热策略反查 WMI 事件

本次 `/sys/bus/platform/devices/INTC1042:00/data_vault` 的 3926 字节逐字节匹配 SSDT2 中 `OCPM=1` 的 `performance` 包，另一支 `balance` 长 3978 字节。跳过外层 148 字节头，LZMA 解压得到 150691 字节。内层 `dptf` 的 `KEYS` 区有 255 项。用同一策略目录内的目标 ID 连接 `apct` 条件和 `apat` 动作，再与 DSDT 的 `_Qxx` 核对。

例如 `_QC9` 写 `ODV6=1`，通知 `IETM`（`0x88`），再发 `WMEN=0x2C4`。主策略中条件 `0x1000=1` 指向目标 130，即 `fan_failure_one`。条件号 19…24 对应 `odvp0`…`odvp5`，从 `0x1000` 起对应 `odvp6` 及后续项。映射依据见 [Intel thermald 的条件枚举](https://github.com/intel/thermal_daemon/blob/master/src/thd_gddv.h) 和 [evaluate_oem_condition](https://github.com/intel/thermal_daemon/blob/master/src/thd_gddv.cpp)。

| EC 查询 | WMI 载荷 | 变化 | 策略名 / 推断 | PL1 / PL2 配置值（W） |
| --- | --- | --- | --- | --- |
| `_QC5` | `2C0` | `ODV3=1` | `normal_safety` | 22 / 40 |
| `_QC4` | `2C1` | `ODV3=0` | 清除此状态 | — |
| `_QC3` | 只通知 IETM | `ODV3=2` | `battery_35C` | 20 / 20 |
| `_QC7` | `2C2` | `ODV4=1` | `inlet_failure`，疑似进风异常 | 10 / 10 |
| `_QC6` | `2C3` | `ODV4=0` | 清除进风异常状态 | — |
| `_QC9` | `2C4` | `ODV6=1` | `fan_failure_one`，疑似单风扇故障 | 12 / 20 |
| `_QCA` | `2C5` | `ODV6=2` | `fan_failure_double`，疑似双风扇故障 | 5 / 10 |
| `_QC8` | `2C6` | `ODV6=0` | 清除风扇故障状态 | — |

PL1 取 `/shared/export/apat`，PL2 取 `/shared/export/f49f4da3-54bf-4f9c-93d2-8f957ac5f1ca/apat`，按 mW 换算。表内数值只代表策略动作。故障触发条件、Linux 是否执行这些动作都未实测。本次 `odvp0`…`odvp8` 为 `0 1 0 0 0 0 0 0 0`。

同一套策略还把 `ODV1=1/2` 分别用于 `normal`（另有供电条件）和 `normal_30C`。`_QBC/_QBD` 正好设置这两个值。`ODV5` 的条件值 101…104 关联 `turbo_tdp` 到 `turbo_tdp3`，其中 `turbo_tdp2` 的 PL1 动作为 41 W。两个模式包中 `/shared/tables/itmt/normal` 都指向 `SEN3`，温度参数分别为 3282 和 3252（约 55 和 52 °C）。`normal_30c` 和 `turbo_tdp2` 的 ITMT 则用到了转轴通道 `SEN9`。

## ERAM 字段索引

`ERAM` 是 `SystemMemory(0xFE0B0300, 0x100)`。`EMEM` 映射同一基址的开头 32 字节，`EM10` 是下表 `10` 的整字节别名。`ERM2` 属于 `EmbeddedControl` 地址空间，包含 `ER10`、`KBL2/KBH2` 和 `KZM2` 等对应偏移。`SMA2` 是另一块 `SystemMemory(0xFE0B0400, 0x80)`，`RDER` 通过它发送命令并等待 EC 返回。下表的偏移只适用于 `ERAM`。

### 输入、开盖、充电加速与天线

| 偏移 | 字段 | 用途与依据 |
| --- | --- | --- |
| 00–03 | `ECMV ECSV ECTV ECRV` | 推测为 EC 版本四段。四个字段均只见声明。`GVER` 返回硬编码的 5、3，`GECV` 固定报失败。 |
| 06 | `ADPW` | 推测为适配器功率或档位，单位未知。 |
| 08.0 / .1 | `FNLK FNST` | `FNLK` 只见声明。`04 06 / GFRS` 实际看 `FNST`，位为 1 返回 1，位为 0 返回 2。Linux `huawei-wmi` 将返回 1、2 映射为 Fn Lock 关、开。本机 `fn_lock_state=1`。 |
| 0A / 0B / 0C.0 | `ECHR ECHT GHSF` | 热事件判断值、条件标志和开关。`_Q38` 在 `GHSF=0` 时通知 `TZ00`。正常启用热管理时，`_TMP` 在 `GHSF=0, ECHT=1, ECHR>42` 时清三项并返回约 101 °C，`GHSF=1` 时返回约 10 °C。`HWWD.GHSW` 可改该位。`ECHR` 本身的单位未知。 |
| 0D.0 / .1 | `CFRA CBOX` | 朝向、在仓状态。`06 37 / GCST` 返回 `[0,!CBOX,CFRA]`。已有四种状态实测，磁吸接入仍须结合 USB 枚举。 |
| 0E | `CTST` | 充电加速 Charge Turbo。`06 33 / SCTS` 把输入 1 编成 `A0`，其余编成 0。`06 34 / GCTS` 只认 `A0`。`CommonUIManagePlugin.dll` 的 `Set/GetChargeTurboStatus`（RVA `0x32FE0/0x33330`）和 `PowerPolicyPlugin.dll` 的 `WmiGetChargerTurboStatus` 对应。 |
| 0F.0 | `MTRA` | 只见声明，用途未知。 |
| 10.0 | `LSTE` | 屏盖，0 开、1 合。`LID0._LID` 取反，`ERLD` 保持原值。图形设备 `_DSM` 也能更新该位。 |
| 10.2 | `PDEN` | 触摸板使能，`02 0F/10 GTPS/STPS`。`MagicTouchPadPlugin.dll` 的 `InitTouchPadOpt`、`SetTouchPadEnable`（RVA `0x75A0/0x4270`）对应。 |
| 10.3 | `TPLS` | 触摸屏使能，`02 14/15 GTPL/STPL`。同插件 `SetScreenEnable`（RVA `0x4670`）和恢复触屏设置路径。注意全局另有一个 8 位 `TPLS`。 |
| 10.4 | `TAEN` | Wi-Fi 天线选择，`06 28 / GWAT` 读此位。`LinkTurbo.exe` 的 `WiTasArbitra::GetAntennaType` 和 `SwitchAntenna`（RVA `0xF8580/0xF8390`）使用 `06 28/27`。本机 `LinkTurbo.log` 在 12 月 8 日明确记录 `WiTas is not supported`，实际切换能力未证实。 |
| 10.6 / .7 | `DCVL ICVL` | 降、升系统音量请求。`06 38 / ADVL` 参数 0 置 `ICVL`，1 置 `DCVL`，同时清另一位。管家 `SetSystemVolume`（RVA `0x34AA0`）使用这两种输入，持续时间和清除时机未知。 |

触摸板和触摸屏开关都从 `EM10` 读整字节，按掩码修改后经 `ERM2.ER10` 下发。其控制范围与[触摸板 HID 设置](touchpad-settings.md)的关系仍待实测。管家另有一对[边缘滑动](sliders.md)路径，音量见上表，亮度用 `06 35 / DTGT`（插件 RVA `0x341C3/0x341DB`），参数 0、1 分别复用亮度加减逻辑并发 `0x282/0x281`。这些是已有固件动作入口，手势输入来自 HID。

### 右侧滑条的音量键路径

Windows `MagicTouchPadPlugin.dll` 的 HID 读取循环（RVA `0x1F7E0`）按报文第 1 字节分派。`04` 进入 `VOLUME_ORDER` 分支（`0x1FD1F`），用第 2 字节是否为 `01` 作为布尔参数，在 `0x1FF1F` 调用 `ULOpermpl::SetSystemVolume`。结合本机采集的 `0E 04 01/02`，向上、向下分别传入 `0x3806/0x13806`，通过 `WMI::GetOutPutUInt`（调用点 `0x34A0D`）进入 `WMAA → ADVL`。已有 Windows 日志记录了手势启用，具体分派依据为静态反汇编。

2026-12-12 补测，Arch Linux `7.3.8-arch1-1`。通过 `huawei-wmi` 的 debugfs 接口单次调用 `06 38 00`，固件返回状态 0。以读取 `call` 前的时间为起点，内置键盘 `AT Translated Set 2 keyboard`（本次 `event2`）在 +22.12 ms 上报 `KEY_VOLUMEUP`（115）按下，+24.10 ms 上报释放，两次 `MSC_SCAN` 均为 `0xB0`。同步监听的触摸板 Consumer Control、Huawei WMI hotkeys 和 `magicbookartd touchpad_slider` 均未上报音量键。

扬声器两声道音量各从 49808 升至 53740（约 76% → 82%），随后恢复到 49808，debugfs 参数也已恢复。单次上调请求足以产生一对完整键事件。下调、连续滑动和亮度路径未做本轮实测。

### 温度、事件位与风扇策略

| 偏移 | 字段 | 用途与依据 |
| --- | --- | --- |
| 1F | `GDTS` | 只见声明。可能是另一数字温度源，无法确定对象。 |
| 20–28 | `TP00 TP01 TP02 TP03 TP04 TP05 TP06 TP07 TP08` | 温度，逐项见九温区表。 |
| 29 / 2B | `TP09 TP0A` | 推测为预留温度槽，两者均无直接读者。 |
| 2A.0–2 | `BTST` | `BAT0._BST` 按 0、1、2、4 返回空闲、放电、充电、临界状态。未匹配的组合值保留包初值。 |
| 2A.3 / .4 | `ABD3 BDT0` | `06 1A / GBAF` 原样返回到 `ACDU/DCZE`。可确认两个电池相关标志，触发条件待定。 |
| 2C | `STNU` | `07 05 / ISIA` 把请求第 2 字节写入并回显。推测为场景编号，取值表未知。 |
| 2D–2F | 见下表 | 三组排列一致的标志位。 |
| 78 | `KZMS` | `ERM2` 同偏移另有 `KZM2`。推测是控制模式，两个名字均只见声明。 |
| 79 | `ZNCJ` | 智能风扇策略字节。`07 08 / IFCI` 写后回读，`07 0D / GSFV` 查询。`HSPPPlugin.dll` 的 `OS2SOCUtil::SetSmartFan`（RVA `0xD37D0`）对应。电源事件 `_QF8` 在 `ACIN=0` 分支写 `A0`。具体档位待定。 |
| 7D / 7F | `PWML DPWM` | 名称提示 PWM，无法定位到特定负载。实际风扇占空比查询走 `GFDT`。 |
| 7E.0 / .1 / .2–3 / .4 / .6 | `DRST DMST DPSC MPWF GUSM` | 只见声明。`DPSC` 占两位，其余各一位，缺少区分显示、供电或其他控制的证据。 |

三组位可用 `_Qxx` 清位和 `WMEN` 值反推。已配对的事件都满足 **载荷 = 0x100 + GTMP 选择号**。例如 `_QEE` 清 `DROF`、`_QEF` 清 `DRUF`，均发 `0x10B`，再对照 `GTMP(0B)` 得到内存。推测 `OF/UF` 是相反方向的温度越界标志，同载荷无法区分方向。`DF` 整列只见声明。

| 位 | 2D | 2E | 2F | 温度源 | 清位的 EC 查询 → WMI 载荷 |
| --- | --- | --- | --- | --- | --- |
| 0 | `CPDF` | `CPOF` | `CPUF` | CPU | `_QE0/_QE1 → 100` |
| 1 | `AMDF` | `AMOF` | `AMUF` | 环境 | `_QF0 → 10F`，仅清 OF |
| 2 | `SCDF` | `SCOF` | `SCUF` | SoC NTC | `_QEA/_QEB → 105` |
| 3 | `TCDF` | `TCOF` | `TCUF` | Type-C | `_QE2/_QE3 → 107` |
| 4 | `T2DF` | `T2OF` | `T2UF` | 推测第二路 Type-C | 三位均无直接引用。`_QFA` 发 `109`，未清这些位，`GTMP` 也无 `09` 分支 |
| 5 | `CGDF` | `CGOF` | `CGUF` | 充电电路 | `_QE6/_QE7 → 108` |
| 6 | `DRDF` | `DROF` | `DRUF` | DDR | `_QEE/_QEF → 10B` |
| 7 | `BADF` | `BAOF` | `BAUF` | 电池 | `_QE8/_QE9 → 10E` |

### 电池、适配器与系统策略

`BAT0._BIX` 选择电流制，容量为 mAh、电流为 mA、电压为 mV。Linux `power_supply` 以微单位导出。本次 `BAT0` 为 DESAY，设计容量 7670 mAh，满充容量 6277 mAh，设计电压 7780 mV，循环 191 次。下表 `GBAI(xx)` 指 `02 0C xx`。Windows `config/PCManager_event_id.xml` 事件 `604001003` 可辅助定位字段含义，参数编号与子命令只在部分区间一致。

| 偏移 | 字段 | 用途与依据 |
| --- | --- | --- |
| 60–67 | `BTOI` | `_BIX[19]` 的电池 OEM 字符串，最多 8 字节。`_BIX[16]` 的型号 `AP16L5J` 是 AML 里的字符串常量。 |
| 80.0 / .1 | `ACIN BTIN` | 外部电源状态、电池在位。`_QF8` 读前者切换热管理参数，后者决定 `BAT0._STA` 是 `1F` 还是 `0F`。OS 查询交流供电使用下文 `OSAC`。 |
| 80.2–7 / 81 | `PWRV BTMN` | 6 位电源值和电池标识是字面推测。`GPCI` 里的 `PWRV` 是局部返回字节，实际按电流绝对值乘 `BTPV` 换算功率。 |
| 82–83 | `BTSN` | 序列号，`_BIX[17]` 转十进制字符串，`GBAI(05)` 取原值。 |
| 84–85 / 86–87 | `BTDC BTDV` | 设计容量、设计电压，`_BIX[2/5]`。 |
| 88–89 | `BTFC` | 上次满充容量，`_BIX[3]`，并用于计算 10% 和 2% 告警容量。 |
| 8A–8B | `BTTP` | 电池容量通知阈值，`_BTP` 对非零参数取除以 10 的商后写入。 |
| 8C–8D | `BTSF` | 推测电池状态标志字，未见引用。 |
| 8E–8F / 90–91 / 92–93 | `BTPR BTPV BTRC` | `_BST[1/2/3]` 依次是 `BTPR` 当前电流、`BTRC` 剩余容量、`BTPV` 当前电压。`GBAI(19/17)` 分别给电压和剩余容量。 |
| 94–95 | `BFCC` | `GBAI(1A)` 的满充容量，管家 RVA `0x363F8` 构造此命令。与 ACPI 报给 Linux 的 `BTFC` 为两个独立位置，数值是否始终相同待测。 |
| 96–97 / 98–99 | `BTCC BTCV` | `GBAI(01/02)`，管家分别列为 ChargingCurrent、ChargingVoltage。推测为电池请求的充电电流、电压。 |
| 9A–9B | `BTEM` | 电池温度，`GTMP(0E)` 以 2730 为零点，差值除以 10，另带符号处理。 |
| 9C–9D | `BTRV` | 只见声明，用途未知。 |
| 9E / 9F | `BRSO BASO` | `GBAI(00)` 返回 `BRSO`，管家称 RSOC（相对电量）。推测 `BASO` 是绝对电量 ASOC，未见引用。 |
| A0.3 / A1 | `XNMS RSA0` | 只见声明。`XNMS` 可能是性能模式的拼音首字母，现有 `GPFM` 查询实际读全局 `OCPM`。 |
| A2.0 / .1 / .2 / .6 / .7 | `UMAF RSA2 GPTP CPID CNFR` | 都未见 EC 字段读写。处理器识别代码引用 SSDT11 的 32 位 `\_SB.CPID`，此处仅一位。 |
| AB.0 | `LOPO` | 开盖开机。管家 `MonPowerPlugin.dll` 的 `Set/GetLidOpenPowerOnStatus`（RVA `0x3B50/0x40A0`）对应 `06 1D/1E SPLO/GPLO`。WMI 值与 EC 位互反，`LOPO=0` 返回 1。 |
| AF / B0 | `PHCC PHCT` | EC 的 CPU PROCHOT 记录。`06 1B / GEPH` 返回 `[0, 任一非零, PHCC, PHCT]`。管家 `WmiGetEcProchotLog`（RVA `0x3D360`）取后三字节，事件配置称 `EC_CPU_prochot`、`prochot_cause1/2`。原因码细分未知。 |
| B6–B7 / B8–B9 / BA–C7 | `DNON DNTW DNTH` | `GBAI(06)` 拼出 2+2+14 字节的电池 DeviceName。 |
| C8–C9 / CC–CD | `BCCT MFDT` | 循环次数（`_BIX[8]`、`GBAI(16)`）和制造日期（`GBAI(04)`，管家 ManufacturerDate）。日期编码待核。 |
| D0 / D2 / D4 / D6 / D8 / DA | `ASTA EUPV ELOV ICDA CADA KECD` | 每项两字节，均只见声明。`EUPV/ELOV` 名称像上下限，量纲、对象都未知。 |
| E0–E1 / E2–E3 | `ACCV DCCV` | 成对的 16 位值，可能区分交流供电和电池供电，具体量未知。 |
| E4 / E5 | `STCP SPCP` | 起充、停充百分比。`03 11 / GBTT` 直接返回两项，本次 `huawei-wmi` 读到 0、100。`03 16 / GBCM` 按起充值 40、70、95 映射到模式 1、2、3，其他归 0。 |
| EC | `ACOP` | 管家称 `AC_OUT`，`PowerPolicyPlugin.dll` 的 `WmiSet/GetAC_OUT`（RVA `0x39940/0x39B60`）对应 `06 25/26 SAOP/GAOP`。原样存取一个字节，计时或状态编码待核。 |
| F0 / F1 | `SHDC WUPC` | 推测为关机、唤醒原因码，未见直接读者。 |
| FB.3 | `OSAC` | `ADP1._PSR` 和 `_Q32` 用它更新 `PWRS`，1 表示 OS 所见外部电源在线。 |

### 键盘与看门狗

| 偏移 | 字段 | 用途与依据 |
| --- | --- | --- |
| 6C / 6D | `KBTL KBTH` | 键盘背光超时，低、高字节，秒。`06 12 / GKBT` 读取，设置走 `ERM2`。 |
| F6 | `KBMF` | `06 13 / GKBM` 读取。快捷键实测 `02/03/04/10` 对应关、低、高、自动。[键盘背光实测](keyboard-backlight.md) |
| F7 | `KBLF` | `06 15 / SKBL` 传入一个字节，推测为背光亮度或级别，范围和模式关系待测。 |
| F8 | `AKBS` | `06 19 / SAKB` 只把输入的位 1 按位或入，推测为键盘相关标志。 |
| FC / FD | `WDTL WDTH` | `HWWD.SWDT` 保存参数并拆低、高字节，`FWDT` 使用保存值刷新。时间单位未知。 |
| FE.0 / .1 | `HWF0 HWF1` | `OWDT` 和 `CWDT` 都将两位置 1，返回码不同。仅凭方法名无法推导两位各自的开关语义。 |
| FE.2–5 | `HWF2 HWF3 HWF4 HWF5` | 只见声明，推测为同组扩展标志。 |
