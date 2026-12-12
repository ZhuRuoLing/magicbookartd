# 磁吸摄像头与收纳仓

2026-11-28 在 HONOR MagicBook Art 14（`MRA-XXX` / `M1020`，BIOS `3.05`）的 Arch Linux 上实测。摄像头为 Shine-Optics `FHD Camera`（`3277:00a8`），磁吸连接后通过 `uvcvideo` 以 UVC 1.50 枚举在 `usb 3-4`，控制器为 `0000:00:14.0`。

## 实测状态

| 摄像头状态 | `CBOX` | `CFRA` | USB 枚举 |
| --- | --- | --- | --- |
| 从收纳仓弹出，尚未磁吸 | `0` | `0` | 无 |
| 放回收纳仓 | `1` | `0` | 无 |
| 磁吸，镜头朝向用户（屏幕侧） | `0` | `0` | 有 |
| 磁吸，镜头朝向 A 面（屏幕背面） | `0` | `1` | 有 |

本机用 `CBOX` 区分是否在仓内，用 USB 枚举判断是否已接上磁吸接口。连接后，`CFRA` 区分镜头朝向。两种朝向都出现了 `/dev/video0`、`/dev/video1` 和 `/dev/media0`。从朝向用户改为朝向 A 面时，内核记录了 USB 断开和同端口重新枚举。

## ACPI 字段

逐表反编译了本机运行时系统表中的 DSDT 和 25 张 SSDT。以下表名对应本机 sysfs 中的编号，括号内为 OEM Table ID。

- DSDT（`MTL`）在 `\_SB.PC00.LPCB.H_EC` 中声明 `ERAM`，类型为 `SystemMemory`，基址为 `0xFE0B0300`。偏移 `0x0D` 处的同一个字节中，位 0 为 `CFRA`，位 1 为 `CBOX`。上表取自对该字段的只读快照。
- `SSDT22`（`xh_mtlp3`）在 `\_SB.PC00.XHCI.RHUB.HS04` 下声明 `FCAM`。Linux 的 `usb3-port4` 固件节点指向 `HS04`。`FCAM._PLD` 在 `CFRA=0` 时返回 `FRONT`，在 `CFRA=1` 时返回 `BACK`。
- `SSDT16`（`WmiTable`）中的厂商 WMI GUID 为 `ABBC0F5B-8EA1-11D1-A000-C90629100000`。`\_SB.WMI1.WMAA` 的方法 ID 为 `1`、输入以 `06 37` 开头时分派到 DSDT 的 `GCST`。`GCST` 返回缓冲区的前 3 字节依次为状态 `0`、取反后的 `CBOX`、原样的 `CFRA`。此接口来自静态反编译，实测读数取自 `ERAM`。
- DSDT 也声明了 I²C 摄像头节点 `CAM0`（`INT3471`）和 `CAM1`（`INT3474`），本机检查时两者的 ACPI 状态均为 `0`。磁吸模组的实测枚举路径是 `HS04`。

## 中断观察

`H_EC._GPE` 返回 `0x6E`。四次操作前后的快照里，该通用 EC 事件计数从 52 依次增至 54、56、58。计数涵盖其他 EC 事件，不能单靠计数识别收纳仓动作。ACPI 表中未找到摄像头或收纳仓专用的 `GpioInt`、独立 IRQ 或传感器引脚声明。具体事件码由 DSDT 和 Windows 回调交叉确认，并在 Linux 下实测。

## 荣耀电脑管家的实现

只读检查了 Windows 系统盘上的 `Program Files/Honor/PCManager`，组件版本为 `17.2.0.38(SP1)`。

- **朝向查询**：`MBAMessageCenter.exe` 加载的 `CommonUIManagePlugin.dll` 通过 `Util.dll` 的 `WMI::GetOutPutUInt` 向 `ROOT\WMI` 中的 `OemWMIMethod` 发出 `06 37`，由 AML `GCST` 计算 `[状态, !CBOX, CFRA]`。插件检查状态字节，再分别读取仓外状态和朝向，并把朝向交给 `CameraPosition` 设置。Windows 日志将 `CFRA=0` 记为 `forward`，`CFRA=1` 记为 `reverse`，与本机四种状态的实测一致。未发现此路径直接映射 EC `ERAM` 的证据。
- **弹出通知**：事件 GUID 为 `ABBC0F5C-8EA1-11D1-A000-C90629100000`，与查询 GUID 不同。DSDT 的 `_Q5B` 写入 `WMEN=0x2E0`（弹出），`_Q5A` 写入 `WMEN=0x2E1`（收回）；两者都调用 `Notify (WMI1, 0xA0)`，`WMI1._WED` 返回 `WMEN`。`Util.dll` 异步订阅 `OemWMIEvent`，把 `Force` 传给 `CameraStatusMonitor::GetWmiUniqueStatusCallBack`，由该回调触发 `HnPopupManager.exe`。
- **与 USB 的区别**：`ProgramData/Comms/PCManager/log/admin` 中，`MBAMessageCenter.log` 于 2026-11-27 `16:11:00.536` 记录 `Detect camera out`，`HnPopupManager.log` 于 `16:11:00.962` 初始化首次弹出引导，相差 426 毫秒；同一轮 USB 到达通知直到 `16:11:33.680` 才出现。磁吸连接和断开走独立的 USB 设备通知。6 秒计时器用于后续的未连接或未收纳提醒，不是立即弹出通知的来源。
- **其他 EC 字段**：从 `PowerPolicyPlugin.dll` 可追到温度和键盘背光模式、超时的 WMI 查询，对应 AML `GVNT`、`GKBM`、`GKBT` 读取 `ERAM`；背光超时设置 `SKBT` 则使用 `EmbeddedControl` 区域。固件还公开充电阈值（`GBTT`）、Fn 键状态（`GFRS`）及经另一 EC `SystemMemory` 区域 `SMA2` 的风扇遥测（`GFNS`）；未逐项确认管家的调用点。
- **直接 MMIO**：开机 Logo 功能经 `HNOs2Ec10x64.sys` 先用 WMI 获得固件缓冲区，再用 `MmMapIoSpace` 映射该缓冲区。CPU 封装功耗监测另走 `OS2SOC.sys`。这两条路径与直接映射摄像头所在的 EC `ERAM` 不同。

## Linux WMI 事件实测

2026-12-08，Arch Linux 内核 `7.3.4-arch1-2`。在内核 WMI 驱动读取 `_WED` 后采集返回对象，并对照 `acpi_bus_generate_netlink_event`。事件 GUID 在 sysfs 下属于 `PNP0C14:02`，`notify_id` 为 `A0`。

| 动作 | ACPI 通知 ID | 内核读到的 `_WED` 整数 |
| --- | --- | --- |
| 弹出 | `0xA0` | `0x2E0` |
| 收回 | `0xA0` | `0x2E1` |

采集到多组交替出现的 `0x2E0` / `0x2E1`，对应的内核 netlink 通知均为 `wmi PNP0C14:02 0xA0`。期间 `HS04` 未枚举摄像头，因此不用等磁吸连接即可收到事件。本机 WMI 核心生成通用 ACPI netlink 通知时把 `data` 设为 `0`，这类通知只带共同的 `0xA0`，不能单靠它区分弹出和收回；区分动作需要 `_WED` 载荷或另读收纳状态。

### 朝向变化

同日补测两个磁吸朝向，同步监听 `_WED`、只读采样 `CFRA` 和查看 `HS04` USB 枚举。两条朝向事件也使用通知 ID `0xA0`：

| 实测场景 | `CFRA` | `_WED` 整数 | DSDT 方法 |
| --- | --- | --- | --- |
| 弹出后首次朝用户接入 | `0 → 0` | 未见朝向事件 | — |
| 翻向 A 面 | `0 → 1` | `0x2E3` | `_Q5D` |
| 翻回朝用户 | `1 → 0` | `0x2E2` | `_Q5C` |

两次 `CFRA` 翻转都在 USB 重新枚举前已被采样到。朝向事件不能当作接入完成通知：无朝向变化也能接入，连接状态仍应看 USB 枚举。Windows 管家的接入回调会另外查询 `CFRA`，不依赖这两条事件。

## EC 声明原文

本机 DSDT（`MTL`）中 `\_SB.PC00.LPCB.H_EC` 下的 `ERAM` 区域与完整字段声明，原样摘自 `iasl` 反编译输出。各字段的偏移、用途、WMI 调用和推断依据见 [ACPI 设备与 EC 字段对照](acpi-ec.md)。

```asl
            OperationRegion (ERAM, SystemMemory, 0xFE0B0300, 0x0100)
            Field (ERAM, QWordAcc, Lock, Preserve)
            {
                ECMV,   8, 
                ECSV,   8, 
                ECTV,   8, 
                ECRV,   8, 
                Offset (0x06), 
                ADPW,   8, 
                Offset (0x08), 
                FNLK,   1, 
                FNST,   1, 
                Offset (0x0A), 
                ECHR,   8, 
                ECHT,   8, 
                GHSF,   1, 
                Offset (0x0D), 
                CFRA,   1, 
                CBOX,   1, 
                Offset (0x0E), 
                CTST,   8, 
                MTRA,   1, 
                Offset (0x10), 
                LSTE,   1, 
                    ,   1, 
                PDEN,   1, 
                TPLS,   1, 
                TAEN,   1, 
                    ,   1, 
                DCVL,   1, 
                ICVL,   1, 
                Offset (0x1F), 
                GDTS,   8, 
                TP00,   8, 
                TP01,   8, 
                TP02,   8, 
                TP03,   8, 
                TP04,   8, 
                TP05,   8, 
                TP06,   8, 
                TP07,   8, 
                TP08,   8, 
                TP09,   8, 
                BTST,   3, 
                ABD3,   1, 
                BDT0,   1, 
                Offset (0x2B), 
                TP0A,   8, 
                STNU,   8, 
                CPDF,   1, 
                AMDF,   1, 
                SCDF,   1, 
                TCDF,   1, 
                T2DF,   1, 
                CGDF,   1, 
                DRDF,   1, 
                BADF,   1, 
                CPOF,   1, 
                AMOF,   1, 
                SCOF,   1, 
                TCOF,   1, 
                T2OF,   1, 
                CGOF,   1, 
                DROF,   1, 
                BAOF,   1, 
                CPUF,   1, 
                AMUF,   1, 
                SCUF,   1, 
                TCUF,   1, 
                T2UF,   1, 
                CGUF,   1, 
                DRUF,   1, 
                BAUF,   1, 
                Offset (0x50), 
                Offset (0x60), 
                BTOI,   64, 
                Offset (0x6C), 
                KBTL,   8, 
                KBTH,   8, 
                Offset (0x78), 
                KZMS,   8, 
                ZNCJ,   8, 
                Offset (0x7D), 
                PWML,   8, 
                DRST,   1, 
                DMST,   1, 
                DPSC,   2, 
                MPWF,   1, 
                    ,   1, 
                GUSM,   1, 
                Offset (0x7F), 
                DPWM,   8, 
                ACIN,   1, 
                BTIN,   1, 
                PWRV,   6, 
                BTMN,   8, 
                BTSN,   16, 
                BTDC,   16, 
                BTDV,   16, 
                BTFC,   16, 
                BTTP,   16, 
                BTSF,   16, 
                BTPR,   16, 
                BTPV,   16, 
                BTRC,   16, 
                BFCC,   16, 
                BTCC,   16, 
                BTCV,   16, 
                BTEM,   16, 
                BTRV,   16, 
                BRSO,   8, 
                BASO,   8, 
                    ,   1, 
                    ,   1, 
                    ,   1, 
                XNMS,   1, 
                Offset (0xA1), 
                RSA0,   8, 
                UMAF,   1, 
                RSA2,   1, 
                GPTP,   1, 
                    ,   3, 
                CPID,   1, 
                CNFR,   1, 
                Offset (0xAB), 
                LOPO,   1, 
                Offset (0xAF), 
                PHCC,   8, 
                PHCT,   8, 
                Offset (0xB6), 
                DNON,   16, 
                DNTW,   16, 
                DNTH,   112, 
                BCCT,   16, 
                Offset (0xCC), 
                MFDT,   16, 
                Offset (0xD0), 
                ASTA,   16, 
                EUPV,   16, 
                ELOV,   16, 
                ICDA,   16, 
                CADA,   16, 
                KECD,   16, 
                Offset (0xE0), 
                ACCV,   16, 
                DCCV,   16, 
                STCP,   8, 
                SPCP,   8, 
                Offset (0xEC), 
                ACOP,   8, 
                Offset (0xF0), 
                SHDC,   8, 
                WUPC,   8, 
                Offset (0xF6), 
                KBMF,   8, 
                KBLF,   8, 
                AKBS,   8, 
                Offset (0xFB), 
                    ,   3, 
                OSAC,   1, 
                Offset (0xFC), 
                WDTL,   8, 
                WDTH,   8, 
                HWF0,   1, 
                HWF1,   1, 
                HWF2,   1, 
                HWF3,   1, 
                HWF4,   1, 
                HWF5,   1
            }
```
