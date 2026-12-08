# 键盘背光

调查对象为 HONOR MagicBook Art 14（`MRA-XXX` / `M1020`，BIOS `3.05`）。静态证据来自本机 DSDT（`MTL`）及 Windows 荣耀电脑管家 `17.2.0.38(SP1)`；运行时结果来自 Arch Linux 上的固件查询及用户观察。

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

DSDT 还定义了 `_Q62`。它根据 `KBMF` 发送 WMI 事件，`0x02`、`0x03`、`0x04`、`0x10` 分别对应 `0x2B1` 至 `0x2B4`，其余值走 `0x2B5`。`SKBM` 接受六个码这一点由 AML 确认；接受某个码不代表快捷键会切到该档，也不代表该档的实际亮灯行为已经确认。

## Linux 实测

2026-12-08，Arch Linux `7.3.4-arch1-2`。临时加载 `acpi_call`，调用固件方法，不访问 `/dev/mem`。用户用键盘快捷键切换档位，同时读取 `GKBM`；实测多次读到 `0x02 → 0x10 → 0x03 → 0x04 → 0x02`。

| 固件模式码 | 观察结果 | 对应的管家菜单值 |
| --- | --- | --- |
| `0x02` | 关闭 | `3` |
| `0x10` | 自动 | `0` |
| `0x03` | 低亮 | `1` |
| `0x04` | 高亮 | `2` |

四档名称先由用户操作快捷键并对照实时读数确认。随后使用 `SKBM` 每隔两秒依次写入 `0x03 → 0x02 → 0x04 → 0x10`，每次 `GKBM` 回读均与写入值一致，用户确认实际表现依次为低亮、关闭、高亮、自动。测试结束后保留自动档，未修改超时。表中的菜单值是按同名档位对照，不是对 Windows 写入路径的实测。

`GKBT` 初始返回 `0f 00`（15 秒），与用户观察的熄灯时间一致。用 `SKBT` 设为 `0` 后，`GKBT` 回读为 `0`，用户观察到背光未熄灭。未验证跨休眠或重启的持久性。

## Windows 调用路径

- **设置页的超时读写**：`hn_plugin_mysetting.dll` 发送 IPC，由 `MBAMessageCenter.exe` 的 `OnRecvKeyboardLightQuery` 和 `OnRecvKeyboardLightSet` 处理。处理函数可以调用 `HnLightModeDll.dll` 的 `HNSDK_GetKbLightTime` 和 `HNSDK_SetKbLightTime` 访问内置键盘设备。对应函数不可用或调用未成功时，处理函数走 `ROOT\WMI`，使用与 `GKBT`、`SKBT` 对应的读写接口。本机 Windows 运行时选择的分支尚未实测。
- **管家诊断**：`PowerPolicyPlugin.dll` 和 `MonSysPerfPlugin.dll` 通过 WMI 读背光模式（`06 13`）与超时（`06 12`）。诊断的 `ResetKeyboardTime` 先发送 `06 14 03` 设固件模式，再发送超时值 `15`。这个固件值 `0x03` 实测为低亮，与设置页菜单值 `3`（关闭）不是同一套编号。

### 模式转换的断点

- **菜单到 IPC 已定位**：`hn_plugin_mysetting.dll` 在 RVA `0x7A7EE` 附近解析菜单字符串为整数，原样装入设置消息 `0x7A0001`，通过 `IPCMessageClient::PostIPCMessage` 发送（RVA `0x7A86F`）。
- **IPC 到菜单也已定位**：插件用 `0x7A0002` 请求查询，注册 `0x7A0003` 回调（RVA `0x76420`），按 32 位整数取出回复并交给 `KeyboardLightModeGetting`（RVA `0x7E9B0`）。显示分支直接用 `0–3` 选文案。
- **缺的是 IPC 对端**：在当前 Windows 安装里尚未定位处理 `0x7A0001` / `0x7A0002` 并返回 `0x7A0003` 的接收方，也未确认该设置路径最终走 WMI 还是其他后端。已定位的 `MBAMessageCenter.exe` 背光 IPC 处理函数是超时路径；诊断代码直读写固件码，不能替代设置页的映射证据。继续查应追 IPC 的运行时路由和接收回调，而不是在菜单函数或 `GKBM` 里找转换表。

已确认的背光路径经标准 ACPI WMI 或内置键盘设备访问。`ERAM` 的访问发生在固件方法内。摄像头使用同一 `ERAM` 区域的背景见 [磁吸摄像头与收纳仓](camera-acpi.md)。

## Linux LED 驱动

`magicbookartd_wmi` 模块绑定机器的 WMI 方法节点，背光功能在 `dkms/honor_kbd_backlight.c` 中通过内核 WMI API 调用 `GKBM` 和 `SKBM`。它通过 WMI 总线事件节点接收背光通知，与 `huawei_wmi` 的旧式事件回调并存。不需要 `acpi_call`，也不直接访问 `/dev/mem`。模块只匹配 `HONOR MRA-XXX / M1020`。

设备注册为 `/sys/class/leds/honor::kbd_backlight`，`max_brightness=2`。关闭、低亮、高亮对应标准值 `0`、`1`、`2`。自动档不会被写入，固件返回 `0x10` 时向桌面报告为关闭。写入 `0` 则真正设置关闭档 `0x02`。超时不受影响。

在 Arch Linux `7.3.7-arch1-1` 上，用快捷键实测到 WMI 通知 `0xA0` 的四种 `_WED` 载荷：`0x2B1`（关）、`0x2B2`（低）、`0x2B3`（高）、`0x2B4`（自动）。启用了 `CONFIG_LEDS_BRIGHTNESS_HW_CHANGED` 时，驱动订阅这些事件，通过 `brightness_hw_changed` 通知 UPower，自动仍上报为 `0`。此路径只发通知，不再次写固件；其他 WMI 事件不处理。换载新版模块后，实测 UPower 发出亮度为 `0`、`1`、`2` 的 `BrightnessChangedWithSource`（来源为 `internal`），用户确认 GNOME 显示了亮度提示条。

在仓库根目录构建和临时加载；需要与运行内核匹配的头文件，以及内核的 ACPI WMI（提供 `wmidev_invoke_method`）和 LED class 支持。启用了模块 BTF 的内核还需要 `pahole`；只做功能测试时可给 `make` 传 `CONFIG_DEBUG_INFO_BTF_MODULES=` 跳过模块 BTF。

```sh
make -C "/usr/lib/modules/$(uname -r)/build" M="$PWD/dkms" modules
sudo insmod dkms/magicbookartd_wmi.ko
cat /sys/class/leds/honor::kbd_backlight/{brightness,max_brightness}
sudo rmmod magicbookartd_wmi
```

从旧版手动切换时，先卸载 `honor_kbd_backlight`，释放它绑定的 WMI 设备，再加载 `magicbookartd_wmi`。

Arch 上可安装独立的 `magicbookartd-dkms-git` 子包。它不依赖 Rust 后台服务，DKMS 在有匹配头文件的内核上构建和更新模块，重启后由 WMI 设备匹配自动加载。手动加载时，已启动的 GNOME 会话可能没有刷新背光控件，可以重新登录再验证。

桌面通过 UPower 的键盘背光接口调节。已在本机以普通用户调用 UPower 的 `SetBrightness`，确认 `1 → 0 → 2` 均可设定并经 sysfs 回读。
