# 荣耀内屏出厂色彩校准

荣耀在 Windows 上用 `BasicDisplayAdapter.dll` 读取每台机器的校准 XML，将其中的 `17 × 17 × 17` 三维查找表（3D LUT）下发给 Intel 显卡驱动。P3 和 sRGB 的 ICC 另走 Windows 的显示器配置文件关联流程。

在这台 Linux 机器上，两份 ICC 已由 colord 关联到内屏，P3 和 sRGB XML 均已通过校验和 FFmpeg 软件验证。Arch 随附的 i915 只对显示版本 35 及以上的主平面暴露 3D LUT。2026-12-11，用补丁模块在本机 Meteor Lake 上成功枚举并提交了 17³ 3D LUT。P3 实际上屏时，按 KMS 文档的样本顺序提交出现了红蓝近似互换。测试程序已改为按 XML 的 B 最快顺序提交，修正效果仍待面板复测。GNOME/Mutter 51.2 的桌面会话目前没有导入或提交这张表的接口。

## Windows 如何找到并加载文件

调查对象来自已挂载的 Windows C 盘。荣耀程序位于 `Program Files/Honor/HnLcdEnhancement`，校准文件和 ICC 位于 `Windows/System32/spool/drivers/color`。用 Ghidra 12.2 Headless 导入 x86-64 PE，通过字符串和导入符号的交叉引用定位函数，再阅读反编译和相应的指令。函数名来自导出符号或日志中的源码签名，地址是该版本二进制的虚拟地址。

1. **色域切换入口。** `LCDServiceTrans.dll!LCDSetColorSpace`（`0x1800268a0`）和 `MonitorManageTrans.dll!MonitorSetColorSpace`（`0x1800098a0`）都调用 `BasicDisplayAdapter.dll!BasicDisplay::SetColorSpace`（`0x18000d790`）。同目录的 `config/Gamut/BasicDisplay.xml` 启用了 `SupportBIOSColorCalibration`，配置的模式为 `Native sRGB P3`，默认值为 P3。这里的默认值是产品配置中的值。
2. **按整机序列号找 XML。** `ColorSetInit::GetAllColorCalibrateFile`（`0x18001ed70`）读取整机序列号并拼接色彩目录、`_display_factory_calibration_`、模式名及 `.xml`。它调用 `Util.dll!SystemInfo::GetDeviceSerialNumber`（`0x18011cf60`），该函数通过 `ROOT\CIMV2` 读取 `Win32_BIOS.SerialNumber`。因此文件名前缀的语义是整机序列号。两份 XML 的 `DUT_SN` 与各自文件名前缀一致，Linux 内屏 EDID 的数值序列号字段为 `0`。本次未取得需要 root 读取的 DMI 序列号做逐字符对照。
3. **本地文件检查和 BIOS 回退。** `VerifyAndLoadSource`（`0x180025750`）先调用 `IsExistColorSetFile`（`0x18001dd20`）检查本地资源。缺失或校验失败时有重新加载分支，其中 `GetSetColorFileFromBIOS`（`0x18001fe70`）通过 `ROOT\WMI` 下的荣耀 `WMI::GetOutPutUIntEx` 逐块读取固件数据，写出 `Xml.zip`，随后由调用方解包并重新检查。块读取函数在 `0x18001fd20`，每次提取 4096 字节。已有 XML 时，Linux 的转换和加载工作可以从文件开始。
4. **解析和校验。** `GetLutFileInfo`（`0x180023860`）读取 `Mode`、`GMP_Feature`、`BCC_Feature` 和其他元数据。解析器 `0x180024be0` 将 `GMP_Feature` 按顺序读成 RGB 整数三元组。`VerifyLutFile`（`0x180025550`）要求一共 4913 个三元组，并将所有通道值的低 8 位逐项 XOR 后与 `BCC_Feature` 比较。`0x180024e80` 再将三通道整数分别除以 `4095.0`，按原顺序转换成浮点样本。除数来自 `0x180088d28` 的 double 常量。
5. **下发给 Intel 显示驱动。** `DisplayIgcl::GetBlockCapability`（`0x180049200`）用 `LoadLibraryW` 加载 Intel 的 `ControlLib.dll`，再取 `ctlInit` 和 `ctlPixelTransformationGetConfig` 等入口。Intel 分支 `0x18005ce40` 查询输出的 pixel transformation 配置，并分派给 `GetSet3DLUT`（`0x18002b3c0`）或 `SetLocal3DLUT`（`0x18002cef0`）。它们最终到达 `0x180026090`，构造目标输出的三维 LUT 配置，并调用 `ctlPixelTransformationSetConfig`。这个函数的自定义校准分支可以直接复制归一化后的样本，另有带矩阵的分支。IGCL 头文件定义了 RGB 三元样本、R 在最外层的排列和 `SET_CUSTOM` 操作。Windows DriverStore 中的 Intel `ControlLib.dll` 确实导出 Get/Set 两个接口。 [Intel IGCL API 头文件](https://github.com/intel/drivers.gpu.control-library/blob/master/include/igcl_api.h)
6. **关联 ICC。** 配置将模式 P3 映射到 `HonorP3.icc`，将 sRGB 映射到 `HonorsRGB.icc`。成功设置 LUT 后的 `0x18002ad10` 分支还调用配置文件关联函数 `0x180028100`。对盘上样本逐字节比较，`config/Gamut/hngamut.zip` 内的两份 ICC 与色彩目录中的副本一致。两个 ICC 都只有 RGB 矩阵、每通道曲线及基本元数据，均无 `vcgt` 或三维 CLUT 标签。

以上流程来自静态分析。Windows 盘上保留的调用日志和 Intel 持久化文件见下文。

## Windows 何时应用校准

用 ILSpy 追踪 `LCD_Service.exe` 和 `MonitorManage.exe` 的 .NET 入口，再用 Ghidra 对照 `LCDServiceTrans.dll`、`MonitorManageTrans.dll` 和 `BasicDisplayAdapter.dll`。读文件、检查当前 LUT 与提交新 LUT 是三个不同步骤。

| 触发条件 | 调用路径 |
| --- | --- |
| 荣耀显示服务启动 | `LCD_Service.Service.OnStart` 在配置含 `/Root/ColorManagement` 时调用 `SetColorMode(false)`。原生入口 `BasicDisplay::SetColorMode`（`0x18000dcc0`）经过 `0x18005fd60` 加载并校验资源。如果加载成功且 WMI 查询的独显直连状态为关闭，就用 `GetSet3DLUT`（`0x18002b3c0`）检查并尝试恢复注册表中的 `ColorMode`。它可读回当前 LUT 并比较多个采样点，比较通过时跳过重复下发。 |
| 设置出厂默认模式 | 同一个 `OnStart` 还会调用 `SetLCDDefaultMode`（`0x18000d920`）。已解析出默认色域且 `HKLM\Software\HONOR\PCManager\LCDEnhancement` 中的 `LCDDisplayMode` 缺失或为 0 时，初始化标记写入成功后调用 `SwitchToDefaultMode`。该分支取产品 XML 的 `DefaultColorSpace` 并尝试应用。本机配置的默认值为 P3。已存在非零的 `LCDDisplayMode` 时，服务启动仍可恢复已保存的模式。 |
| 打开荣耀显示管理的色域控件 | `ShowColorAdjustment → InitBuiltInMonitor → ColorModeSelectMenu.Init` 读取上次保存的 `ColorMode`。值缺失或不受支持时回退到 Native，再在允许的条件下调用 `SwitchColorMode`。非 QDCM 分支在显示入口前先检查色彩资源。 |
| 用户选择内屏 P3 或 sRGB | `ColorModeSelectMenu.AddMenuItem` 绑定的点击处理先保存 `ColorMode`，再通过 `SwitchColorMode → MonitorSetColorSpace → BasicDisplay::SetColorSpace` 进入目标模式的 `SetLocal3DLUT`。调用失败时界面层有一次重试。HDR 界面状态或支持独显直连且当前处于直连时，点击处理跳过切换。 |
| 电子书模式切换 | `BasicDisplay::OpenOffEBook` 使用同一 Intel 输出分发函数的另一条分支。按 P3/sRGB 下发时，`SetLocal3DLUT` 也会读取 `EBookSwitch`。为 1 时，代码可以把电子书色彩矩阵与内屏目标变换一起载入。 |
| 显示设置变化、HDMI 热插拔和唤醒 | 常规回调会更新输出和 HDR/ACM、独显直连等状态。唤醒监听匹配 Windows 事件 507，等待 5 秒后刷新 HDMI 和显示模式状态，再通知界面。沿这些回调未发现无条件重传内屏 P3/sRGB LUT 的调用。另有 `NvwaC` 专用的刷新率变化回调，检测到刷新率列表变化且支持色彩管理时，会重新应用 `ColorMode`。本机盘上的 `config/Gamut/BasicDisplay.xml` 与安装包内的 `config/Temp/MooreA/BasicDisplay.xml` 完全一致。 |

三维 LUT 的 Intel 提交流程还要求 IGCL 能枚举该输出、输出同时为 active 和 attached，并且查询到类型 2 的 3D LUT 块。提交前，`0x180026090` 调用 `0x180042f40`，对选中的活动显示路径读取 Windows 的 `DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO`。查询成功且 `advancedColorEnabled` 为 1 时，函数返回成功并跳过 Intel setter。普通模式设置会请求 IGCL 的 `PERSIST_ACROSS_POWER_EVENTS`，与软件在每次唤醒时主动重传是两种机制。外接显示器菜单通过 `seticc` 走 ICC 配置关联。 [Intel IGCL API 头文件](https://github.com/intel/drivers.gpu.control-library/blob/master/include/igcl_api.h)

对 Windows `SOFTWARE` hive 只读核对，`HKLM\Software\HONOR\PCManager\LCDEnhancement` 保存着 `ColorMode=P3`、`LCDDisplayMode=1`、`IsSupportColorManagement=1`、`IsupportBIOSColorCalibration=1`、`HdrAcmEnabled=0`、`UniqueDirectEnabled=0`、`EBookSwitch=0` 和 `DisplayType=DISPLAY_TYPE_INTEL`。默认模式的初始化标记已经写入，保存的校准目标为 P3。实际启动时是否重新写入要看实时输出状态和 LUT 读回结果。

## Intel 驱动如何接收和应用 3D LUT

Windows DriverStore 中有两个 Intel 驱动包。本节分析 `iigd_dch.inf_amd64_25e4990074cb39f6`，INF 的 `DriverVer` 为 `32.0.101.8993`，其中的 `ControlLib.dll` 与 `Windows/System32/ControlLib.dll` 逐字节一致。INF 通过 `ControlApiPath` 指向本包的 `IntelControlLib.dll`，并把 `igdkmdn64.sys` 登记为内核驱动。用 Ghidra 12.2 反编译两个用户态 DLL，并对内核 PE 局部反编译。内核分发表、间接调用和寄存器表用指令与 PE 原始数据交叉核对。

| 阶段 | 反编译证据 |
| --- | --- |
| 进入 Intel 运行库 | `ControlLib.dll` 在 `0x18000e0e0` 查询 `ControlApiPath`，导出函数 `0x18000aa40` 通过 `GetProcAddress` 转发 `ctlPixelTransformationSetConfig`。`IntelControlLib.dll` 对应导出为 `0x1800078c0`，显示输出对象的函数表将其分派到 `0x180033d80`。 |
| 打包样本 | `0x180033d80` 将 3D LUT 块送入专用的 `Set3dLut`（`0x180037570`）。`0x180034d90` 按原顺序读取 R、G、B double。对这里的非负归一化样本，每通道取 `min(1023, trunc(x * 1024 + 0.5))`，然后写入同一个 32 位字的位 `29:20`、`19:10`、`9:0`。4913 个采样字共 19652 字节。根据此公式离线计算，两份 XML 的白点从 `4087, 4095, 4057` 转成 `1022, 1023, 1014`。 |
| 越过用户态与内核边界 | `Set3dLut` 经 WDDM 函数表进入 `InvokeKernelModeDriver`（`0x1800505a0`）和 `InvokeDriverEscape`（`0x180050210`）。后者通过 `Gdi32.dll!D3DKMTEscape` 提交驱动私有请求。设置命令编号为 `0x10`，其专用结构长度为 `0x4cd5`，含输出标识、启用状态和采样数据。启用持久化时，用户态还有在 `C:\Intel\Logs` 保存 LUT 的分支。 |
| 内核接收并设置显示状态 | `igdkmdn64.sys` 的 `0x140223660` 按请求编号查表。读取原始表验证，`0x10` 对应 `0x140223e09`，它检查相同的结构长度并转到 `0x140228a30`。`0x140290630` 将采样内容复制到内部结构，`0x1402178e0` 管理每输出的 LUT 状态，`0x14024dee0` 将配置转交给显示硬件操作表的 `+0x2b8` 槽位。 |
| 写显示引擎 | 查到四个初始化函数向该槽位写入不同的硬件后端。其中一个经 `0x140073ce0` 跳到 `0x14015b570`。该函数按 pipe 从 `0x141d3d2d8` 取寄存器三元组，读控制状态、准备索引自动递增、提交 `0x1331` 个样本写入并使能 LUT。四个后端使用的寄存器表都有相同的 Pipe A/B 地址。 |

| 寄存器 | Pipe A | Pipe B |
| --- | --- | --- |
| 控制 `LUT_3D_CTL` | `0x490a4` | `0x491a4` |
| 索引 `LUT_3D_INDEX` | `0x490a8` | `0x491a8` |
| 数据 `LUT_3D_DATA` | `0x490ac` | `0x491ac` |

这些地址、RGB 位域以及索引自动递增位与 Linux i915 的寄存器定义吻合。静态分析已连通从 IGCL 到内核硬件后端的调用路径。尚未在 Windows 上动态确认这台机器一次 P3/sRGB 切换选中了哪个后端、绑定到哪一级，或完成了寄存器写入。 [Linux i915 3D LUT 寄存器与加载实现](https://github.com/torvalds/linux/commit/65db7a1f9cf772d733358de032fee60ad770c1e8)

## Windows 留下的运行证据

`C:\Intel\Logs\LUT_8388688.bin` 是最直接的证据。文件正好有 19,652 字节，按小端 32 位解出 4913 个 RGB10 采样。把荣耀 P3 XML 的 RGB12 数据按上一节的 Intel 量化公式重打包，**4913 个采样全部匹配，整个文件逐字节相同**。同法打包的 sRGB 只有两个采样相同。

同一时段的荣耀 `IPCHelperForLcdService.log0` 记录了实机名 `MooreA` 和 `HDR status:0`。该日志在 Windows 本地时间 2026-12-08 10:02:12.328 记录 `(SetColorMode)`。Windows `SYSTEM` hive 的时区为 `Pacific Standard Time`，按该时区换算，Intel 文件的修改时间是 10:02:12.379880，晚 51.88 毫秒，并且处于下一条荣耀日志 10:02:12.399 之前。

`IntelControlLib.dll` 中只有 `Set3dLut`（`0x180037570`）调用 `Store3dLut`（`0x18003ab60`）。它要等驱动私有请求返回成功、驱动状态翻译为成功，且调用方要求持久化，才会进入写文件分支。时间、数据和代码三者吻合，支持该次 P3 LUT 被 Intel Windows 驱动接收并持久化。文件保存的是提交的数据，盘上没有这一刻的显示寄存器读回或色度计结果。

| 功能 | Windows 本地时间和证据 |
| --- | --- |
| 电子书模式 | 12 月 8 日 09:47:55 和 09:47:56 两次切换都有 `lcdservice.log` 的 `SwitchEbookMode`、IPC 日志的 `OpenOffEBook` 以及 `BasicDisplayAdapter.log0` 的 `ebook enter`。这些记录证明实机走到了电子书的原生入口。对应的 3D LUT setter 返回值未保留。 |
| 护眼模式 | 09:47:59 有 `SwitchEyeProtect` 和 `SetGammaInRgb`，之后 IPC 日志记录 `SetTemperature`，原生日志记录 `SetTemperatureForIntel` 和 `HwSetOneDLUT`。这是一次使用 Intel 一维 LUT 的调用链。 |
| P3 ICC | `ProgramData\Comms\PCManager\log\admin\MonitorColor.log` 在 09:47:55.275 和 09:47:56.398 对 `EDO4179` 关联 `HonorP3.icc`，记录 `ColorProfileSetDisplayDefaultAssociation ret: 0`。该显示器标识与 Linux EDID 厂商 EDO、产品号 `0x4179` 一致。 |

荣耀日志位于 `ProgramData\Comms\HnLcdEnhancement\log`，ICC 关联日志在上述 PCManager 目录。可用以下命令在项目根目录重现持久化文件比对。命令只读取已提取的 XML 和 Windows 盘上的文件。

```bash
python3 - windows-color-profiles/*_display_factory_calibration_P3.xml \
  /run/media/takeneko/0694D61B94D60D55/Intel/Logs/LUT_8388688.bin <<'PY'
import struct
import sys
from itertools import batched
from pathlib import Path
from xml.etree import ElementTree

xml, driver_file = map(Path, sys.argv[1:])
lut = ElementTree.parse(xml).getroot().findtext("GMP_Feature", "")
channels = [min(1023, int(int(value) / 4095 * 1024 + 0.5))
            for value in lut.replace(",", " ").split()]
assert len(channels) == 3 * 17**3
expected = b"".join(struct.pack("<I", r << 20 | g << 10 | b)
                    for r, g, b in batched(channels, 3))
assert driver_file.read_bytes() == expected
print(f"Identical: {len(expected)} bytes, {len(expected) // 4} samples")
PY
```

## XML 的实际数据

两份文件的根节点为 `DisplayEngineConfig`。`GMP_Feature` 各有 289 行，每行 17 个 RGB 三元组。以 `r`、`g`、`b` 表示 0 到 16 的采样索引，Windows 展平索引是 `(r * 17 + g) * 17 + b`，即 B 变化最快。`DUTInfo_Feature` 记录序列号和测量字段。两份样本的 `Calibration_White` 和校准后原色字段均为零，不能据此判断实际的校准误差。

| 模式 | 样本数 | BCC 文件值 / 实算值 | 纯红输入的 LUT 输出 | 纯绿输入的 LUT 输出 | 纯蓝输入的 LUT 输出 |
| --- | ---: | ---: | --- | --- | --- |
| P3 | 4913 | 89 / 89 | `3735, 525, 13` | `1379, 3917, 557` | `798, 817, 4009` |
| sRGB | 4913 | 167 / 167 | `3436, 947, 601` | `2162, 3898, 1299` | `767, 783, 3838` |

两份 XML 都记录 `Origin_White` 的色度为 `xy = (0.311641, 0.326492)`，可与 D65 的 `(0.3127, 0.3290)` 对照。两份 LUT 的满白输出均为 `4087, 4095, 4057`。以 4095 满码计，R 降约 0.20%，G 保持满码，B 降约 0.93%。两表的非黑中性灰阶样本也都是 G 高于 R、R 高于 B。码值描述的是送给显示管线的调整量，面板输出的色度变化还取决于各原色的响应。

## Linux 上的实测

这台机器是 Intel Meteor Lake-P（PCI `8086:7d55`），内屏为 `eDP-1`（EDID 名称 EDO14.55）。测试时运行 Arch Linux `7.3.7-arch1-1`、i915、GNOME Shell/Mutter 51.2（Wayland）和 colord 1.4.8。

### 随附 i915 的基线

| 检查 | 结果 |
| --- | --- |
| colord | 两份荣耀 ICC 都已关联到内屏，P3 排在首位。 |
| CRTC 色彩属性 | `modetest` 显示内屏连接到 CRTC 152，有 129 点 `DEGAMMA_LUT`、`CTM`、1024 点 `GAMMA_LUT`。这些接口可以表达一维曲线和矩阵。 |
| 平面色彩管线 | 用 libdrm 在同一 fd 成功启用 `DRM_CLIENT_CAP_ATOMIC` 和 `DRM_CLIENT_CAP_PLANE_COLOR_PIPELINE`。读取活动 plane 35 的管线 41 并沿 `NEXT` 枚举，得到 128 点 1D LUT → 3×4 矩阵 → 32 点 1D LUT。当前为 Bypass。其余 11 条公布的管线也只有这三类块，均无 `DRM_COLOROP_3D_LUT`。 |
| GNOME/Mutter 校准路径 | Mutter 51.2 读取 ICC 的 `vcgt` 等字段来构建显示校准，源码中该路径调用 `meta_color_profile_generate_gamma_lut`，并设置 CRTC gamma LUT。本机两份 ICC 不含 `vcgt`，上述路径也未见 XML 或任意 3D LUT 的导入入口。 |
| 软件 LUT | 将两份 XML 的样本除以 4095，重排为 R 变化最快的 `.cube`，交给 FFmpeg `lut3d=interp=tetrahedral`。对每份 LUT 的八个 RGB 立方体角点，用 16 位 RGB 输入和输出比对，最大差值为一个 16 位码值。该测试验证文件转换与软件应用，未测量面板输出。 |

KMS 的 3D LUT UAPI 已定义 `DRM_COLOROP_3D_LUT`，对外数据顺序为 R 变化最快。i915 的内部函数 `intel_color_crtc_has_3dlut()` 对显示版本 12 及以上的 Pipe A/B 返回真，但基线源码中 `intel_color_pipeline.c` 的 `plane_has_3dlut()` 还要求显示版本至少为 35，并且必须是主平面。两个条件分别在 Arch 随附的 `i915.ko` 的反汇编中得到确认，比较常量为 `0xb` 和 `0x22`，走大于分支。Meteor Lake 的显示版本是 14，因此基线查询不到 3D LUT 块。

- [Linux DRM/KMS 色彩管线文档](https://docs.kernel.org/gpu/drm-kms.html)
- [i915 增加 3D LUT 的提交，含版本限制和 17³ 四面体插值配置](https://github.com/torvalds/linux/commit/65db7a1f9cf772d733358de032fee60ad770c1e8)
- [i915 调整 3D LUT 在平面色彩管线中的位置](https://github.com/torvalds/linux/commit/7261305d22a729fb7f8a3187414c145a492787d4)
- [Mutter 51.2 的 ICC 校准处理](https://github.com/GNOME/mutter/blob/51.2/src/backends/meta-color-profile.c)
- [Mutter 51.2 的显示设备校准路径](https://github.com/GNOME/mutter/blob/51.2/src/backends/meta-color-device.c)
- [FFmpeg 的 lut3d 滤镜](https://ffmpeg.org/ffmpeg-filters.html#lut3d-1)

### 补丁模块和硬件提交（2026-12-11）

基线源码取自 `archlinux/linux` 的 `v7.3.7-arch1`，提交为 `204f2ceb8d9107233807e5772c57c361fa8c6f48`。补丁让显示版本 14 也能进入 3D LUT 管线，适用范围仍是 Pipe A/B 的主平面。用完整源码树和已安装内核的配置及 `Module.symvers` 构建 i915 模块，构建时显式指定 `KERNELRELEASE=7.3.7-arch1-1`，产物的 `vermagic` 与运行内核一致。直接把 i915 当成外部模块交给 Arch 的 headers 目录构建时，tracepoint 头文件路径解析失败。 [i915 测试补丁](i915-meteor-lake-3dlut.patch)

systemd-boot 的 `i915-lut-test.conf` 复用 `vmlinuz-linux`，加载包含补丁模块的独立 `initramfs-i915-test.img`。原有 `arch.conf` 继续使用 Arch 的 initramfs。重启后，`bootctl status` 显示当前启动项为 `i915-lut-test.conf`，`/sys/module/i915/srcversion` 为 `2FD211D2F560462943FED8E`，与补丁产物一致。

| 检查 | 结果 |
| --- | --- |
| KMS 属性 | 活动 CRTC 159 的主平面 35 暴露管线 41，顺序为 128 点 1D LUT → 3×4 矩阵 → 17³ 3D LUT（colorop 53）→ 32 点 1D LUT。对象 ID 是本次启动枚举的值。 |
| Atomic `TEST_ONLY` | GNOME 会话运行时，独立进程的请求返回 `EACCES`。停止 GDM 后，操作者确认 4913 点 identity LUT 通过 `TEST_ONLY`。这一步验证了 atomic 状态检查。 |
| 实际显示 | 停止 GDM 后，`drm-direct-test` 用同一张 PNG 在 `3120×2080` 的 eDP 主平面上分别运行 `original`（绕过平面色彩管线）和 `corrected`（启用荣耀 P3 LUT）。程序报告两种模式均提交成功，并在退出时恢复了原平面。内核日志在测试期间记录过一次 `CPU pipe A FIFO underrun`，触发条件尚未确定。 |
| GDM 重启后的 KMS 状态 | 在 TTY 停止 GDM 后执行 `--lut-only`，提交 P3 LUT 后退出，再启动 GDM 并登录 GNOME。只读查询确认 `eDP-1` 仍连接到 CRTC 159，主平面 35 的 `COLOR_PIPELINE=41`，3D LUT colorop 53 的 `BYPASS=0`、`DATA=581`。blob 581 的 78,608 字节与按 B 最快顺序编码的 P3 XML 逐字节一致。 |
| GDM 启动前后的硬件状态 | `--lut-only` 退出后、启动 GDM 前读得 Pipe A 的 `LUT_3D_CTL_A=0x00000000`（21:08:10）。启动 GDM 并登录 GNOME 后再次读得 `0x00000000`（21:11:24）。两次读数的使能位均为 0。操作者目视未见桌面变化。 |
| 测试图上屏时的硬件状态 | 同时提交测试图和 LUT 后，在图仍上屏时读得 Pipe A 的 `LUT_3D_CTL_A=0x80000000`，bit 31 为 1。 |
| 画面采集 | 两份 `/dev/fb0` dump 分别取前 25,958,400 字节，以 `3120×2080`、32 bpp 的 `bgr0` 解码，均显示 fbdev 的 TTY 内容。两份文件各有 2048 字节尾部数据。KMS plane 缓冲区抓取也只能检查送入显示管线的像素，LUT 之后的面板输出需要目视或仪器测量。 |

最初的测试程序按 KMS UAPI 把 XML 重排成 R 变化最快。实机目视发现 `original` 的通道正常，只有 `corrected` 出现红色变蓝、绿色基本正常的现象。i915 的 `glk_load_lut_3d()` 按 blob 顺序写入自动递增的数据寄存器，RGB 位域也与 Windows 驱动一致。结合 Windows 路径保留 B 最快的样本顺序，现象符合硬件查表时 R/B 输入轴顺序与这次提交不一致的假设。当前 CLI 为本机实验保留 XML 的 B 最快顺序，PNG 的 XRGB8888 打包和每个 LUT 样本的 RGB 通道顺序照旧。这个改动偏离 KMS UAPI，仍需用非对称 LUT 和纯色测试图确认实际索引顺序。 [DRM 直显测试实现](../src/feature/cli/drm.rs)

实机目视对比中，校色前的白色看起来略泛红。XML 的原始白点与 D65 有小幅差异，LUT 码值本身无法判定面板是否偏红。校正后的白点字段为零，本次也没有色度计读数，因此白点变化的方向和幅度尚未得到仪器验证。

GNOME 会话活跃时由 Mutter 持有 DRM master，`magicbookartd` 系统服务即使以 root 运行也无法同时直接提交该主平面。daemon 可以负责读取、校验和提供校准数据，桌面应用仍需要拥有 KMS 的合成器完成提交。

本次用 `I915_GET_PIPE_FROM_CRTC_ID` 确认内屏 CRTC 159 走 Pipe A。用 root 只读查询 `LUT_3D_CTL_A`。该寄存器的 bit 31 是 `LUT_3D_ENABLE`，bits 23:22 为 1 表示绑定到 Plane 1。 [i915 寄存器定义](https://github.com/archlinux/linux/blob/v7.3.7-arch1/drivers/gpu/drm/i915/display/intel_color_regs.h)

```sh
sudo intel_reg --pci-slot=0000:00:02.0 read 0x490a4 0x491a4
```

测试图上屏期间读到了硬件使能位。按当前 i915 的寄存器定义，`0x80000000` 的绑定字段为 0，对应 `LUT_3D_BIND_PIPE`。驱动的 `glk_lut_3d_commit()` 启用分支写入的是 `ENABLE | READY | BIND_PLANE_1`，因此本机的实际绑定位置仍待核实。`--lut-only` 退出后、启动 GDM 前的读数为 0，仍需查明仅提交 LUT 时是否曾短暂写入使能位。

源码中，`intel_plane_copy_uapi_to_hw_state()` 清空驱动的平面硬件状态后，从本次 atomic 请求纳入的 colorop 状态复制 LUT。若后续平面更新没有纳入该 colorop，KMS 属性仍可保留原 blob，而 `intel_color_plane_commit_arm()` 可能按空的 `hw.lut_3d` 关闭硬件 LUT。目前尚无证据确定哪次平面更新触发了这条路径。

## 需要的额外工作

- **在某个软件里应用 LUT**已有可行路径。转换成 `.cube` 后可以交给支持 3D LUT 的处理器。在视频编辑里使用前应确认素材的输入色彩空间，因为这里的 LUT 面向特定显示器和模式。
- **在 GNOME 桌面应用原表**需要 Mutter 或另一个能控制输出的合成器支持每输出 3D LUT。可通过屏幕合成着色器采样 3D 纹理。还要确定 Windows 应用这张表时的输入传递函数和处理阶段，避免对同一画面重复做 ICC、色域转换或 HDR 色调映射。直通扫描路径也需要经过同一变换，或在该校准启用时退回合成。最终用内屏测试图和色度计对照 Windows 的 P3/sRGB 模式。离线测试所用的四面体插值已经验证能工作，Intel 驱动实际使用的插值仍待核实。
- **验证 i915 的硬件行为**先用非对称 LUT 和纯色测试图复测 B 最快顺序，分别确认 identity LUT 和 P3/sRGB 的实际显示。还需确认插值、处理阶段、关屏恢复、直通扫描及与 gamma/HDR 的交互，并检查 FIFO underrun 能否复现。
- **只用当前 KMS 属性近似**可以拟合 `1D LUT → 矩阵 → 1D LUT`，再用整张 3D 表或实测色块评估误差。本次未拟合，也没有证据表明该近似在这两种模式下能达到所需的色准。

## 复现

Ghidra 里可从 `BasicDisplayAdapter.dll` 的 `GMP_Feature`、`BCC_Feature`、`ctlPixelTransformationSetConfig` 和色彩目录字符串查看交叉引用，再跳到上面的函数地址。查询内屏路径可运行 `modetest -M i915 -D /dev/dri/card1 -c -e -p`。对 plane 色彩块的查询，先设置两个 client cap，再用 `drmModeObjectGetProperties` 读取 plane 的 `COLOR_PIPELINE` 枚举值和 `DRM_MODE_OBJECT_COLOROP` 对象的 `TYPE`、`SIZE`、`NEXT`。沿 `NEXT` 走到 0 即结束。

Intel 部分可在 Ghidra 用 `IntelControlLib.dll` 的导出和 `Set3dLut`、`D3DKMTEscape` 日志字符串查交叉引用。对 Windows 内核文件，局部分析 `0x140223660` 的跳转和 `0x14026b780` 的间接调用，再看 `0x14015b570` 及对应的数据表。下面的命令检查磁盘上由 `modinfo -n i915` 找到的 Arch 模块。测试启动中的模块版本可从 `/sys/module/i915/srcversion` 核对。

```bash
zstd -dc "$(modinfo -n i915)" > /tmp/honor-i915.ko
objdump -dr --disassemble=intel_color_crtc_has_3dlut /tmp/honor-i915.ko
objdump -dr --disassemble=intel_color_pipeline_plane_init /tmp/honor-i915.ko
```

### TTY 直显对比

进入 `Arch Linux (i915 3D LUT test)` 启动项，在仓库根目录执行 `cargo build --release`。保存桌面工作后切换到 TTY。用同一张 PNG 分别运行两种模式，每次按 `q` 退出并恢复原平面，然后启动 GDM。脚本默认选择荣耀 P3 XML。 [DRM 测试脚本](../tools/drm-direct-test.sh)

```sh
sudo systemctl stop gdm
./tools/drm-direct-test.sh original /path/to/test-chart.png
./tools/drm-direct-test.sh corrected /path/to/test-chart.png
sudo systemctl start gdm
```

需要测试 sRGB 时，在停止 GDM 后直接传入对应 XML。程序将 PNG 解码成 8 位通道后送入测试帧缓冲区，嵌入的色彩配置文件不参与变换。

```sh
target/release/magicbookartd drm-direct-test \
  --lut windows-color-profiles/*_display_factory_calibration_sRGB.xml \
  --image /path/to/test-chart.png \
  --mode corrected
```

要复测 GDM 启动后的 LUT 状态，在 TTY 停止 GDM 后运行 `./tools/drm-direct-test.sh --lut-only`，再启动 GDM 并登录。该模式提交 P3 LUT 后立即退出，继续使用现有帧缓冲区。程序会打印 plane、pipeline、colorop 和 blob ID，可用 libdrm 读回 `COLOR_PIPELINE`、`BYPASS`、`DATA` 并对照本次提交结果。

### 转换为软件 LUT

下面的转换命令以 P3 为例，输出到 `/tmp`。把模式名和输出文件名换成 sRGB 可转换另一份。这一步只写 `.cube`，不会修改桌面配置。

```bash
python3 - windows-color-profiles/*_display_factory_calibration_P3.xml /tmp/honor-p3.cube <<'PY'
import sys
from functools import reduce
from itertools import product
from operator import xor
from pathlib import Path
from xml.etree import ElementTree

source, destination = map(Path, sys.argv[1:])
root = ElementTree.parse(source).getroot()
if root.tag != "DisplayEngineConfig":
    raise ValueError("Unexpected XML root")
values = [
    int(value)
    for value in root.findtext("GMP_Feature", "").replace(",", " ").split()
]
size = 17
if len(values) != 3 * size**3 or any(not 0 <= value <= 4095 for value in values):
    raise ValueError("Invalid 17×17×17 RGB table")
checksum = reduce(xor, (value & 0xff for value in values), 0)
if checksum != int(root.findtext("BCC_Feature", "")):
    raise ValueError("BCC_Feature mismatch")

with destination.open("w", encoding="ascii") as cube:
    cube.write(f"LUT_3D_SIZE {size}\nDOMAIN_MIN 0 0 0\nDOMAIN_MAX 1 1 1\n")
    for b, g, r in product(range(size), repeat=3):
        start = 3 * ((r * size + g) * size + b)
        rgb = values[start:start + 3]
        cube.write(" ".join(f"{value / 4095:.10f}" for value in rgb) + "\n")
PY
```

软件探测时，可将八个 RGB 角点依次编码为一帧 `8x1` 的 `rgb48le` 原始图像，每通道输入为 0 或 65535。分别用两份 LUT 运行下列命令，再逐通道和 XML 对应角点的 `round(value * 65535 / 4095)` 对比。

```bash
ffmpeg -f rawvideo -pixel_format rgb48le -video_size 8x1 -i corners.rgb48le \
  -vf lut3d=file=/tmp/honor-p3.cube:interp=tetrahedral -frames:v 1 \
  -c:v rawvideo -pix_fmt rgb48le -f rawvideo /tmp/honor-p3-corners.rgb48le
```

### 样本 SHA-256

| 文件 | SHA-256 |
| --- | --- |
| `BasicDisplayAdapter.dll` | `3c6f6c8a94cc78a49628d59b87192206d4bc4a0529702cdfc667139b9d1b431d` |
| `Util.dll` | `e0a8e39c15b781717eab6d83befe5ff8870bfd3790e43f6837bd520d1a4ba473` |
| `LCD_Service.exe` | `1aec845cfd73c1b3c44dee9c974acce40746c463de304c90a159f1428b5f9641` |
| `MonitorManage.exe` | `ce025d79cdf7ea9c5e984fe7d02863b9d856f555178110a6751f51bcfacbdbe7` |
| `ControlLib.dll` | `9cf604aa8907749d366ed08ba06d9065b286e2e1f653d842a90ebe15e7a55963` |
| `IntelControlLib.dll` | `0187188c31e21200bea47da08ca1f40fab36b94c538cc52251facde2c5d86306` |
| `igdkmdn64.sys` | `7bf13e57b78cb0368dfe616f8e6c191dcf30a718e8148fd363a564a06092686a` |
| `LUT_8388688.bin` | `53560bd17a0d4b5aacd656cd3541cbee1e8b42baa61056085822a0b46104cae2` |
| `*_display_factory_calibration_P3.xml` | `a8ba6ffd6f9a2a96efc88643a6be058a9e4bf1ddd0f3b1a7e8c9e4ff21ed0f0b` |
| `*_display_factory_calibration_sRGB.xml` | `632c0d32e7c8b80ca5399f2eb9750f17dd78108b4dee275bf03d228e3ed56879` |
