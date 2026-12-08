# 键盘背光

静态检查范围为 HONOR MagicBook Art 14（`MRA-XXX` / `M1020`，BIOS `3.05`）的本机 DSDT（`MTL`）和 Windows 上的荣耀电脑管家 `17.2.0.38(SP1)`。菜单项来自安装资源，固件行为来自 AML 和 Windows 二进制反汇编。未在实机上切换背光或计时。

## 管家设置菜单

| 亮度模式 | 菜单值 |
| --- | ---: |
| 自动 | `0` |
| 低亮 | `1` |
| 高亮 | `2` |
| 关闭 | `3` |

| 闲置后关闭 | 菜单值 |
| --- | ---: |
| 5 秒 | `5` |
| 10 秒 | `10` |
| 15 秒（界面标为默认） | `15` |
| 30 秒 | `30` |
| 1 分钟 | `60` |
| 5 分钟 | `300` |
| 永不 | `0` |

菜单值来自 `res/layout/settingMenu_keyboard_litil.xml` 和 `res/layout/settingMenu_keyboard.xml` 的 `userdata`，文案取自 `res/values/zh_CN.res` 和 `en_US.res`。`hn_plugin_mysetting.dll` 从菜单读取这两组值并分别发送 IPC。超时有限值以秒计，`0` 在界面上显示为「永不」。

## 本机固件

| 功能 | AML 方法 | EC 路径 |
| --- | --- | --- |
| 读取模式 | `GKBM` | 从 `ERAM`（`SystemMemory`）读取 `KBMF`。 |
| 设置模式 | `SKBM` | 只接受 `0x00`、`0x01`、`0x02`、`0x03`、`0x04`、`0x10`，通过 `ECWT` 更新 `KBMF`。 |
| 读取超时 | `GKBT` | 从 `ERAM` 读取 `KBTL`、`KBTH`。Windows 调用方把两字节合成一个小端 16 位整数。 |
| 设置超时 | `SKBT` | 将低、高字节写入 `EmbeddedControl` 区域 `ERM2` 的 `KBL2`、`KBH2`。AML 未枚举预设时长，也未检查数值范围。 |

DSDT 还定义了 `_Q62`。它根据 `KBMF` 发送 WMI 事件，`0x02`、`0x03`、`0x04`、`0x10` 分别对应 `0x2B1` 至 `0x2B4`，其余值走 `0x2B5`。固件模式码和界面枚举的对应关系仍待验证。`SKBM` 接受六个码这一点由 AML 确认，各码的实际亮灯行为及 `SKBT` 在七个预设以外的行为仍待实测。

## Windows 调用路径

- **设置页的超时读写**：`hn_plugin_mysetting.dll` 发送 IPC，由 `MBAMessageCenter.exe` 的 `OnRecvKeyboardLightQuery` 和 `OnRecvKeyboardLightSet` 处理。处理函数可以调用 `HnLightModeDll.dll` 的 `HNSDK_GetKbLightTime` 和 `HNSDK_SetKbLightTime` 访问内置键盘设备。对应函数不可用或调用未成功时，处理函数走 `ROOT\WMI`，使用与 `GKBT`、`SKBT` 对应的读写接口。本机 Windows 运行时选择的分支尚未实测。
- **管家诊断**：`PowerPolicyPlugin.dll` 通过 WMI 查询背光模式和超时。`MonSysPerfPlugin.dll` 的 `PowerSystemSettingManager` 也通过 WMI 读这两项。其 `ResetKeyboardTime` 在同一例程中先发送固件模式值 `0x03`，再发送超时值 `15`。这是诊断重置使用的值，设置页的「关闭」也使用数值 `3`，两者的对应关系还未追到接收端。

已确认的背光路径经标准 ACPI WMI 或内置键盘设备访问。`ERAM` 的访问发生在固件方法内。摄像头使用同一 `ERAM` 区域的背景见 [磁吸摄像头与收纳仓](camera-acpi.md)。
