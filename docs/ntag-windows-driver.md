# NFC Windows 驱动包初步分析

来源：用户提供 `/tmp/NFC 20.6.0.11_Firmware.zip`。本次只做离线解包、INF/字符串/PE 反汇编检查，没有运行安装器，也没有访问 NFC 芯片。

## 包内容

外层 ZIP 包含 `ReleaseDoc/changelog_NFC.docx` 与 `Software/HONOR MagicBook Art 14 2025_NFC_20.6.0.11.zip`。内层 ZIP 是两层 NSIS 安装器，逐层用 7-Zip 解出：

- `NFC/SpbNfcDriver.inf`
- `NFC/SpbNfcDriver.sys`（x86-64 内核驱动）
- `NFC/spbsamples.cat`
- `install.cmd`（调用 pnputil 安装 INF）

虽外层文件名带 Firmware，实际载荷是 Windows 驱动包；未发现独立固件镜像或芯片数据手册。

解包目录：`/tmp/magicbookartd-nfc/driver/`。UTF-8 INF 副本：`/tmp/magicbookartd-nfc/SpbNfcDriver.inf.txt`。临时目录不保证长期保留。

## 确定的证据

INF 关键字段：

```ini
Class = System
DriverVer = 06/27/2024,20.6.0.11
%SpbNfcDriver.DeviceDesc%=SpbNfcDriver_Device, ACPI\NTAG0001
HKR,Settings,"isInterrupt",0x00010001,1
ProviderName = "Honor"
SpbNfcDriver.DeviceDesc = "SPB Nfc Peripheral Driver"
```

`ACPI\NTAG0001` 精确匹配本机 ACPI 设备，因此该包不是仅名称相似，而是明确支持这台机器暴露的 NFC 节点。INF 配置启用第一个中断资源，与 ACPI 的 GPIO 中断相符。

更新说明明确写：“此驱动为NFC驱动，用于完成近距离无线数据传输功能。”

驱动中可见：

```text
\DosDevices\SPBNFCDRIVER
\Device\RESOURCE_HUB\
D:\ZM\NFC-Code\PC_NFC\Pc_Nfc_Hidot\sys\x64\Release\SpbNfcDriver.pdb
```

- `SPBNFCDRIVER` 是追查上层软件访问接口的关键搜索词，通常对应 Win32 设备路径 `\\.\SPBNFCDRIVER`。
- WDFLDR 导入与 RESOURCE_HUB 字符串支持其为 KMDF/SPB 外设驱动的判断。
- PDB 路径只是编译时残留，包中没有 PDB 或源代码。`Hidot` 不能单凭名称解释为芯片厂商。
- PE 导入有 SHA-256 相关 BCrypt 函数；仅能说明包含哈希相关逻辑，不能据此推断鉴权协议。
- INF 实际 `Class=System`，末尾虽有未引用的 `ClassName="Proximity"` 字符串，不能把它当成注册了标准 Proximity/NFC 类的证据。

## 可继续逆向的入口

静态反汇编在 VA `0x140002429` 发现分派常量 `0x04001c00` 和 `0x04001c04`，分别调用 `0x140003b30`、`0x1400032f4`；在 `0x140002037` 发现比较常量 `0x04001c20`。这些是疑似 IOCTL 的追踪线索，尚未恢复参数结构和语义，不应直接拿来操作设备。

下一步可分析上述分派函数与 SPB 传输调用，恢复寄存器地址、读写顺序和缓冲区结构；也可在管家组件中搜索 `SPBNFCDRIVER`，定位使用这些接口的上层程序。

## 尚不能确定

没有发现明确的芯片型号（如具体 NXP NTAG 型号）、寄存器协议、NDEF 内容格式或上层手机协同协议。NFC 用途与驱动匹配已确认；“NXP 动态标签”仍只是候选判断，不能升级为型号定论。

## 校验值

```text
SHA256 outer ZIP:
526cb06d63a8669e9f864527475686ae2f27d4fec815127cb122f85dd3ee5484
SHA256 SpbNfcDriver.sys:
ed5e405f958afb4ce7b19dec22672423e0e2601a9a2e0c188b110229e0f7602c
```
