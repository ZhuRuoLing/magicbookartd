# NTAG0001 / NFC 设备调查

## 运行时确认

- I²C 节点：`/sys/bus/i2c/devices/i2c-NTAG0001:00`。
- ACPI HID：`NTAG0001`，modalias：`acpi:NTAG0001:`。
- ACPI 路径：`\_SB_.PC00.I2C1.NFC_`。
- ACPI status：15（0x0f），固件声明设备存在、启用、显示于 UI、工作正常。这不是对芯片响应的实测。
- 位于 Linux `i2c-1`，控制器 PCI `0000:00:15.1`；与 `TOPS0102` 触摸板共用总线。
- 当前没有 `driver` 链接；本机当前内核 `modules.alias` 中未找到 NTAG 匹配项。

## DSDT 证据

使用仓库已有 `src/dsdt.dat` 反编译，OEM ID 为 HONOR、Table ID 为 MTL，长度 512405 字节，与运行时 DSDT 公布长度一致；没有权限直接读取运行时 DSDT，未做逐字节比对。运行时 ACPI 路径与下述节点相符。

```asl
            Device (NFC)
            {
                Name (_HID, "NTAG0001")  // _HID: Hardware ID
                Method (_STA, 0, NotSerialized)  // _STA: Status
                {
                    Return (0x0F)
                }

                Method (_CRS, 0, NotSerialized)  // _CRS: Current Resource Settings
                {
                    Name (SBUF, ResourceTemplate ()
                    {
                        I2cSerialBusV2 (0x0057, ControllerInitiated, 0x00061A80,
                            AddressingMode7Bit, "\\_SB.PC00.I2C1",
                            0x00, ResourceConsumer, , Exclusive,
                            )
                        GpioInt (Edge, ActiveHigh, Exclusive, PullUp, 0x0000,
                            "\\_SB.GPI0", 0x00, ResourceConsumer, ,
                            )
                            {   // Pin list
                                0x0000
                            }
                    })
                    CreateWordField (SBUF, 0x38, INT1)
                    INT1 = GNUM (0x00141087)
                    Return (SBUF) /* \_SB_.PC00.I2C1.NFC_._CRS.SBUF */
                }
            }
```

- 7-bit I²C 地址 `0x57`。
- 总线速度 `0x61a80` = 400000 Hz。
- GPIO 中断：边沿触发、高有效、上拉。
- 中断引脚由 `GNUM(0x00141087)` 动态换算；不能把模板里的 0 直接当作真实 GPIO 号。
- 节点未声明 `PNP0C50`，与触摸板的标准 HID-over-I²C 接口不同。

单独反编译 DSDT 有外部方法未解析警告；没有加载全部 SSDT，不对全表完整性作保证。以上 NFC 节点资源可直接辨认。

## 判断

ACPI 明确命名为 NFC，结合 NTAG 标识，很可能是 NFC 动态标签/双接口标签芯片，用于手机与笔记本碰一碰、设备识别和跨设备连接引导。NXP NTAG I²C 系列或兼容实现是候选，但仅凭自定义 ACPI ID 和地址无法确认厂商、具体芯片型号或数据格式。

不能据此认为它是支持任意刷卡、读卡或支付的通用 NFC 读卡器。若属于动态标签，通常是手机作为读卡端，笔记本经 I²C 管理标签内容或交换数据。

本次只检查 sysfs 与离线 ACPI，没有扫描总线、读写芯片寄存器或修改设备配置。确认具体芯片可继续检查 Windows 的 NTAG0001 驱动 INF/驱动文件，或在明确协议后进行只读识别。

后续已检查用户提供的 NFC Windows 包，INF 精确匹配本机 `ACPI\NTAG0001`。详见 [Windows 驱动包分析](ntag-windows-driver.md)。
