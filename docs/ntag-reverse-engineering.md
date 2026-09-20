# NTAG 通用标签功能可行性：第一轮逆向

> 当前入口为 `magicbookartd nfc`，详见 [README](../README.md#nfc-标签-cli)。下文 examples 命令为实测历史记录，对应重复代码已删除。


## 当前结论

**通用 NDEF 内容写入有可行性，但尚未验证；任意 NTAG 型号/UID 的完整模拟没有证据支持。**

Windows `.sys` 提供 I²C 读写，且在写路径加入一碰传格式校验/改写。因此驱动限制不能直接等同于芯片限制。Linux 直接访问芯片可能允许普通 NDEF，但必须先确认芯片型号、存储映射、锁定状态和现有内容。

用户确认此硬件用于荣耀一碰传。驱动与 ACPI 的来源见 [驱动包记录](ntag-windows-driver.md)、[ACPI 记录](ntag-acpi.md)。

## 方法与可复现产物

- 输入：SHA256 `ed5e405f958afb4ce7b19dec22672423e0e2601a9a2e0c188b110229e0f7602c` 的 `SpbNfcDriver.sys`。
- Ghidra headless 完成自动分析，工程 `/tmp/magicbookartd-nfc/ghidra-project/nfc.gpr`。
- 全部反编译文本 `/tmp/magicbookartd-nfc/decompiled.c`。
- WDF 注释反汇编 `/tmp/magicbookartd-nfc/annotated.asm`。
- 导出脚本保存在 `tools/reverse/ExportNfc.java`。
- WDF 函数表参照微软公开 [KMDF 1.15 wdffuncenum.h](https://github.com/microsoft/Windows-Driver-Frameworks/blob/main/src/publicinc/wdf/kmdf/1.15/wdffuncenum.h)，x64 索引乘 8 对应间接调用偏移。

Ghidra 未自动解析 CFG guard dispatch 的真实函数签名，所以它输出的某些 WDF 参数为 0 或无类型。下述关键调用通过原始汇编加载的 WDF 表偏移交叉确认，不能直接将反编译代码当成可编译驱动源码。

## 已确认的 Windows 接口

| 入口/地址（PE VA） | 作用与依据 |
| --- | --- |
| `0x04001c00` → `0x140003b30` | 打开 RESOURCE_HUB I²C target；调用表 `+0x540 = WdfIoTargetOpen` |
| `0x04001c04` → `0x1400032f4` | 关闭 target；`+0x550 = WdfIoTargetClose` |
| `0x04001c20` → `0x140004124` | 挂起可取消的请求，保存到 context `+0x60`；结合中断路径，判断为等待中断通知 |
| `0x140002910` → `0x140003d60` | 读路径：RetrieveOutputMemory → FormatRequestForRead → 异步发送 |
| `0x140002af0` → `0x1400042c8` | 写路径：RetrieveInputMemory → `0x140003160` 内容检查/改写 → FormatRequestForWrite → 异步发送 |

这几个 IOCTL 不是 NDEF 写入指令，前两条是底层连接管理。读写使用独立请求路径。没有看到驱动把一段 NDEF 自动封装成芯片命令；它把通过检查的用户缓冲区交给 I²C target。

## 写入过滤器 `0x140003160`

- 输入不足 2 字节：拒绝。
- 恰好 2 字节：接受，不进行内容判断。**这与两字节地址指针写入相容，但不能单凭此证实地址格式。**
- 其余输入：先执行特殊地址过滤器 `0x140002fb8`；不匹配时按第二字节做分派。
- 第二字节 `0x10..0x80` 的对应路径要求总长 18 字节；`0x90` 要求 17 字节。
- `0x10` 路径检查缓冲区偏移 6 是否为 `0x33`，对偏移 9 起的 9 字节做 SHA-256 比较并维护 context `+0x69` 状态。
- `0x20/0x30/0x40` 路径在上述状态允许时，分别对 16/16/9 字节做 SHA-256 比较。
- `0x50/0x60` 在长度检查后通过。
- `0x70/0x80/0x90` 分别把输入中 6/16/10 字节替换成对应数据 SHA-256 摘要的前缀。

SHA-256 来自 BCrypt，无 secret 参数的 hash 创建可见于 `0x140001b40`；不应将这段代码笼统称为加密。比较常量的业务含义尚未全部恢复。

### 特殊写入 `0x140002fb8`

| 输入前缀 | 长度 | 驱动行为 |
| --- | --- | --- |
| `00 0a` | 3 | 第三个字节 OR `f8` 后允许 |
| `00 0b` | 3 | 第三个字节强制 `ff` 后允许 |
| `03 88` | 6 | 后四字节替换为驱动 `0x140006210` 的固定数据 |
| `03 8c` | 3 | 允许 |

这些很像标签存储/配置地址，但没有芯片手册印证。尤其 `00 0a/00 0b` 的位强制操作可能涉及锁位或保护配置，**不能把 Windows 初始化操作直接照搬到 Linux**。

## 对通用标签的意义

1. 若它是双接口动态标签，目标应是“管理本机标签的 NDEF 内容”，例如 URL、文本，而不是用软件实时模拟任意 NTAG 射频协议。
2. 当前样本的两字节头 + 16 字节数据布局与地址式存储访问相容；也与部分 NXP NTAG I²C 的一字节块地址接口不同，不能继续仅凭 NTAG0001 猜测 NXP 型号。
3. Windows 内核过滤器含明显的业务数据约束。绕开这层自有设备的软件限制，不等于硬件用户区未锁定；芯片锁位和射频访问权限需要独立确认。
4. 目前没有证据支持改写出厂 UID、任意 NTAG213/215/216 型号仿真、协议切换或通用读卡模式。

## 下一步实验

- 先用手机 NFC TagInfo / NFC Tools 只读本机标签，记录 IC 信息、技术列表、容量、NDEF 类型和是否可写，尽量导出原始 dump。
- 用实际 IC 信息选择正确手册，确认 I²C 寻址方式与受保护区域。
- 若需要主机读取，先准备只读的指定地址事务和原始备份；本机目前没有 `/dev/i2c-*`，须先启用 i2c-dev 并安排设备权限。不要对共享触摸板总线盲扫。
- 只有确认可恢复的用户区和容量后，才实现带备份/恢复的 NDEF URL/文本写入，并用手机回读验证。

本轮未读写芯片，没有改动现有一碰传数据。尚未实现硬件写入 CLI，因为存储映射、锁位及实际芯片都未确认。

## 手机射频侧实测（用户提供）

```text
ISO/IEC 14443-3 (Type A) compatible
NOT ISO/IEC 14443-2 (Type A) compatible
Tech: android.nfc.tech.NfcA, android.nfc.tech.Ndef
Maximum transceive length: 253 bytes
Default maximum transceive time-out: 618 ms
UID: 1D:xx:xx:xx:xx:xx:xx（公开文档隐藏设备唯一标识）
ATQA: 0x4400
SAK: 0x00
```

Android 已暴露 Ndef 技术，证明当前射频侧可被系统识别为 NDEF 标签；这加强了将本机作为通用网址/文本标签的可行性，但没有证明主机 I²C 写入协议或可写性。

7 字节 UID、NfcA 和 SAK=00 与 Type 2 标签特征相容，仍需进一步确认；不是具体 NTAG 型号证明。ATQA 的 0x4400 可能源于工具对原始字节 44 00 的显示顺序，不据此下型号结论。UID 首字节 1D 与常见 NXP 标签的 04 不符，不再优先假设为 NXP 原厂 NTAG；也不只凭 UID 指定其他厂商。

253 字节是 Android 报告的单次 transceive 上限，不是标签存储容量。618 ms 为读卡端超时设置，不是芯片型号证据。“NOT ISO/IEC 14443-2 compatible”是扫描工具的报告，普通 Android NFC API 并非射频物理层合规测试仪，不能解释为设备无法正常 NFC 通信。

仍需 NDEF 最大容量、isWritable/只读状态及当前记录类型或原始 NDEF 数据，随后对照芯片手册或进一步只读识别来确定 I²C 存储布局。

## 截图突破：确认 URL 白名单与存储布局线索

用户提供 `/tmp/Screenshot_2026-09-21-01-14-43-53.jpg`，并确认已将标签备份到手机。该备份没有导入本项目；不能将截图或重建的 NDEF 当成完整芯片备份。

截图内容：

- 第一条：URI，`https://www.hihonor.com/global/support/magic_link_welcome/`。Payload 51 字节，首字节 `04` 为 `https://`，剩余 50 字节为网址。
- 第二条：MIME，`application/vnd.huawei.handoff.ndefmsg`，payload 44 字节，业务内容暂未解码。
- 消息总长 140 字节，可用消息容量 868，Read & Write。
- CC：`E1 10 6D 00`，Type 2 NDEF mapping 1.0，数据区容量 `0x6d * 8 = 872` 字节，无读写限制。868 是应用报告的消息容量，两者不能混用。

将 URI 的 50 字节以 9/16/16/9 分块做 SHA-256，**四段逐字节匹配驱动内嵌常量**：

| 驱动常量 VA | 输入 |
| --- | --- |
| `0x140006170` | `www.hihon` |
| `0x140006190` | `or.com/global/su` |
| `0x1400061b0` | `pport/magic_link` |
| `0x1400061d0` | `_welcome/` |

可复现验证：`python3 tools/reverse/check_ndef_evidence.py`，不访问硬件。

因此 `0x140003160` 等函数的 SHA-256 比较是 **Windows 驱动对荣耀网址的白名单检查**，并非射频芯片要求 NDEF 只能包含荣耀内容。

假设 NDEF TLV 从字节地址 `0x0010` 开始，则前 7 字节为 `03 8c 91 01 33 55 04`，随后是网址。加上两字节 I²C 地址头后，驱动检查的 buffer[6]=33、buffer[9..]=首 9 字节网址，恰好全部吻合；后续地址 0x20/0x30/0x40 的 16/16/9 字节也吻合。这是 **两字节地址 + 16 字节数据、NDEF TLV 起于 0x10** 的强证据，仍需主机读取与 RF dump 比对后才能视为实机确认。

特殊写入 `03 88` 的固定 payload 已提取为 `00 00 ff ff`。0x388=904，处于 CC 所述数据区末端（0x10+872=0x378，若上述映射成立）之外，更应按配置/保护区域候选看待，不进行试写。

当前可行性判断进一步增强：普通 NDEF URL/文本不需要重现 Windows 白名单。尚缺 Linux 侧读取验证；芯片具体型号、写入时序和分页限制仍未知。下一步可先以已推导的两字节地址格式做小范围读取并验证 CC/TLV，不修改 NDEF、锁位或保护区域。

### Linux 寻址实机确认

用户运行 `ntag_probe --read`，CC 与首块数据逐字节匹配截图，已确认 I²C 0x57、两字节大端指针、STOP 分隔读取，以及 CC 0x000c / NDEF TLV 0x0010。当前仍未写入，分页写入和完成时序未验证。只读备份命令见 [probe 文档](ntag-probe.md)。

### 通用 NDEF 可行性已实测确认

用户确认：通过 `ntag_ndef apply` 改为 `https://example.com/` 成功，随后执行恢复并确认已恢复原内容。通用 NDEF URL 管理在本机可行，已不只是静态推断。备份、实验步骤及边界见 [探测与写入记录](ntag-probe.md)。文本及其他 NDEF 类型、正式 CLI 集成尚未实现；UID/任意 NTAG 型号模拟不在本次已验证能力内。

## 请求入口复核：是否支持读取外部 NFC 标签

针对 20.6.0.11 版本重新检查 `DeviceAdd` 的队列注册、默认请求分派、设备控制回调及 GPIO 完成路径。结论：**发现的是内置标签存储访问和中断通知接口，没有发现主动读取外部标签的接口。** 这是该驱动暴露能力的结论，不等于已掌握芯片全部未公开指令。

### 请求入口与命令表

`0x140001000` 初始化两个 WDF 队列。第一个以 `0x140001f50` 为默认请求处理程序；第二个注册 Read=`0x140002910`、Write=`0x140002af0`、DeviceControl=`0x140002360`，结构先清零，未见额外 InternalDeviceControl 回调注册。

| Windows 请求 | 实际行为 | 是否主动读外部标签 |
| --- | --- | --- |
| `0x04001c00` | 根据 ACPI connection ID 打开 RESOURCE_HUB/SPB target | 否 |
| `0x04001c04` | 关闭 SPB target | 否 |
| `0x04001c20` | 等待一次 GPIO 中断，可取消，最多挂起一个等待请求 | 未见读卡行为 |
| ReadFile/读请求 | 对固定 ACPI I²C 从设备执行读取；本机已验证可读内置 NDEF 存储 | 否，不能据此当成 RF 读卡 |
| WriteFile/写请求 | 经业务过滤器处理后写同一 I²C target | 没有识别到寻卡/收发指令 |

默认分派先用 WdfRequestGetParameters 检查请求类型为 DeviceControl（0x0e）且代码为 0x04001c20，符合时单独处理，其余转入第二队列。第二队列只接受 0x04001c00 和 0x04001c04，其他控制码完成为 `STATUS_INVALID_DEVICE_REQUEST`（0xc0000010）。因此前文记录的三个代码现在可确认语义，而不仅是常量搜索猜测。

### 中断命令细节

`0x140004124` 把等待请求标记为可取消并存到 context+0x60；已有请求时返回 `STATUS_INVALID_DEVICE_STATE`（0xc0000184）。GPIO 回调 `0x140002200` 调用 `0x140003570`，取出并清空该指针，解除取消标记，调用 `WdfRequestComplete(request, STATUS_SUCCESS)`。

这一完成路径没有读取 I²C 数据、检索用户输出缓冲区或填入 UID/NDEF，也没有执行寻卡命令。因此它是“发生了一个硬件中断”的通知。中断物理含义可能是手机 RF 场、RF 读写活动或芯片配置的其他事件；驱动本身没有辨别，不能直接命名为“检测到外部标签”或“手机已完成读取”。

### 能力判断与后续方向

已实测的角色是笔记本作为 Type 2/NDEF 标签，由手机作为读卡器读取。要让笔记本读取独立的无源标签，还需要芯片具有 RF 场发生器及 reader/initiator 模式；当前驱动、ACPI 和实际标签行为均未提供这种能力的证据。不能单靠增加 CLI 的 read 命令把标签芯片变成读卡器。

值得继续探索的是 GPIO 事件通知：将手机靠近/读取与中断关联后，可为 daemon 增加标签访问事件。但这仍需对照芯片文档或实测，不能仅凭一次 GPIO 边沿判断事件种类。

未向设备发送未知控制码或配置写入；本轮仅做静态复核。

## ST25DV04K 数据手册对照

对照 STMicroelectronics `ST25DV04K/ST25DV16K/ST25DV64K` 数据手册后，当前设备**不是 ST25DV04K**，证据如下：

| 项目 | 本机实测 | ST25DV04K 数据手册 | 结论 |
| --- | --- | --- | --- |
| RF 技术 | Android `NfcA` + `Ndef`，ISO/IEC 14443-3 Type A | ISO/IEC 15693 / NFC Forum Type 5；Android 应显示 NfcV | 明确不匹配 |
| 容量 | NDEF 最大 868 字节，CC `E1 10 6D 00`，I²C 用户区 872 字节 | 4 Kbit = 512 字节用户存储 | 不匹配 |
| I²C | 7-bit 从机 `0x57`；两字节地址，用户区从 `0x0000` 映射 | 数据手册要求 E2=0 的器件选择地址，具体地址由器件地址引脚/配置决定；系统区使用 E2=1 | 本机报文格式与其标准描述不吻合 |
| RF UID | 7 字节 `1D:F3:BA:EA:03:00:10` | ST25DV UID 为 ISO 15693 8 字节 UID | 不匹配 |
| RF 存储组织 | Type 2 TLV/NDEF，CC 位于 `0x000c` | Type 5/ISO15693 4-byte block 组织 | 不匹配 |

ST25DV 系列虽然也有 I²C、RF 双接口、GPO 中断和 mailbox/FTM，功能概念相似，容易因为 ACPI 的 `NTAG` 名称而误判；但 RF 技术、容量、UID 长度和 CC 格式已经排除 ST25DV04K。当前设备更接近 Type 2 动态 NFC 标签或厂商定制兼容实现。

比较依据：ST25DV04K 数据手册说明 I²C 用户存储为 512 字节、RF 使用 ISO/IEC 15693/Type 5、RF 按 4 字节块访问；本机 Android 与 I²C 实测结果见本文前述章节。没有使用 ST25DV 的配置/锁定位定义去解释本机地址，避免把相似的双接口特性当成型号证据。

## FM11NT082C 对照（候选型号）

用户给出的完整订货号为 `FM11NT082C-NTCZ-DNC-T-G`。复旦微官方技术手册 [FM11NT082C_ps_chs.pdf](https://www.fmsh.com/AjaxFile/DownLoadFile.aspx?FilePath=/UpLoadFile/20230104/FM11NT082C_ps_chs.pdf&fileExt=file) 的规格与本机几乎逐项吻合：

| 项目 | 本机实测 | FM11NT082C 手册 | 判断 |
| --- | --- | --- | --- |
| RF 协议 | NFC-A / ISO 14443-3 Type A | ISO/IEC 14443-A，支持 ISO14443-3/4 | 匹配 |
| UID | 7 字节 | 独立 7-byte UID，出厂不可改写 | 匹配 |
| EEPROM 总量 | 地址空间至配置区约 1 KiB | 1 KiB（8 Kbit） | 匹配 |
| 用户区 | CC `E1 10 6D 00`，NDEF 最大 868；I²C 用户区 872 字节 | 用户区 888 字节（RF Block 04h–E1h） | 匹配（NDEF/TLV 头部占用差异） |
| I²C 写入 | 7-bit `0x57`，两字节地址，16-byte 页写 | 7-bit 从机、400 kHz 推荐、16-byte Page 写 | 匹配 |
| 中断 | ACPI GPIO IRQ | 芯片 IRQ 引脚，可配置有效电平 | 高度吻合 |

手册还明确说明接触接口和非接触接口共享 EEPROM，接触接口按 16 字节 Page 组织；这正好解释了当前 Linux 实现使用的“两字节地址 + 最多 16 字节、页内写入”的事务格式。芯片的 I²C 地址存放在配置区且可配置，因此 `0x57` 是本机配置值，不能视为该型号固定默认地址。

结论：**FM11NT082C-NTCZ-DNC-T-G 是目前最符合全部实测证据的芯片候选，可信度很高；但在没有拆机读芯片丝印或读取不可变芯片 ID 前，仍应称为“高置信度识别”，不写成绝对确认。** 订货号后缀属于封装/温度/出货选项，不影响上述协议和存储规格判断。
