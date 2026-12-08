# HONOR MagicBook Art 14 启动 Logo 支持验证

**本机通过荣耀电脑管家的自定义启动 Logo 能力检查，固件端的启用条件更严格。** `HONOR MRA-XXX / M1020` 的 SMBIOS 标志为 `3`，而安装包中的 BIOS `3.05` 只对标志 `2` 设置固件支持变量。本机查询实测返回状态 `1`、容量代码 `0`、地址 `0`，符合固件未启用该功能时的分支。

## 本机证据

| 条件 | 核对结果 |
| --- | --- |
| 管家的能力判断 | `BasicService/Util.dll` 的 `DE::IsSupportBiosLogo`（`0x1800a8430`）读取 SMBIOS Type 11 的第一条 OEM 字符串。长度至少为 10 且第 10 个字符为 `2` 或 `3` 时返回真。`PCManagerMainService.exe` 的 `OnRecLogoSupportQuery`（`0x1400457d0`）据此回复 `1` 或 `0`。 |
| 本机的能力标志 | 已挂载 Windows C 盘的 `Windows/System32/config/SOFTWARE` 中，`HKLM\SOFTWARE\HONOR\BIOS` 下的 `OemType11` 为 `$HUA011CN31000`，第 10 个字符为 `3`。同键的 `BIOSVersion` 为 `3.05`。Linux 上用 `dmidecode --oem-string 1` 读到同一个 OEM 字符串，当前 DMI 的 BIOS 版本也为 `3.05`。 |
| OEM 字符串的来源 | `PCManagerMainService.exe` 的 `WriteHonorBiosInfo`（`0x14002ee40`）调用 `SmBiosHelper::GetOemString1`，再写入 `OemType11`。`ProgramData/Comms/PCManager/log/admin/PCManagerMainService.log` 于 `2026-12-08 10:00:30.897` 记录该值写入成功。 |
| 驱动及固件接口 | 离线 `SYSTEM` hive 的 `Select\Current` 为 `1`。`ControlSet001\Services\HNOs2ECx64` 登记了 `C:\Program Files\HONOR\PCManager\HNOs2EC10x64.sys`，`Type=1`、`Start=2`。当前 Linux 枚举到 GUID `ABBC0F5B-8EA1-11D1-A000-C90629100000`，对象 ID 为 `AA`，有 2 个实例，父设备是 ACPI `\_SB.WMI1`。 |

## 安装包与本机固件核对

离线拆开 `BIOS 3.05(Service)_Firmware.zip` 的内层 ZIP 和两层 NSIS，得到 EFI 更新程序 `MRMTL305.BIN`。其中 `$_IFLASH_BIOSIMG` 封装的 SPI 镜像从文件偏移 `0x1e3210` 开始，长度 32 MiB，含 Intel Flash Descriptor 和 16 MiB BIOS 区域。该 SPI 镜像的 SHA-256 为 `15f5d8669768bc7220bebcef4a7d3e98f95e5f6a4596896a10402c9b2958`。

- 镜像偏移 `0x12b0000` 的 `$BVDT` 记录 BIOS `3.05`、平台 `MooreA` 和 `$RDATE` 字节 `25 03 07`。解压后的 `PcdSmmDxe` 原始数据还有 `HONOR;3.05;03/07/2025;`、`MRA-XXX` 及 `MRA-XXX-PCB`，与当前 Linux DMI 一致。
- `$BVDT` 内的 `$ESRT` 记录固件资源 GUID `38ae4200-63c2-4bd7-8ac2-cbaff69be0f5` 和版本 `0x00030005`。C 盘 `SYSTEM` hive 中的系统固件硬件 ID 包含同一个 GUID 和 `REV_30005`。
- 从固件的 `WmiCallbackSmm` 原始段提取 `WmiTable`，与本机此前导出的 4,568 字节 SSDT16 比较。两者只差表头的 OEM ID、校验和以及 `HNVS` 的 8 字节地址和长度。镜像用 `0x55AA55AA` 占位，本机导出表填入实际值。DSDT 均为 512,405 字节，AML 正文相差 48 字节，涉及运行时地址、长度、`SS3` 值和 `_EDL` 到 `XEDL` 的改名。

据此确认安装包载荷与本机对应同一个固件发布版本。实机 SPI 未读取，整片闪存的字节一致性尚未核对。

## Logo 读写路径

1. **支持查询。** 管家通过 `IsSupportBiosLogo` 判断机型是否支持。服务的状态查询（`0x140044c10`）另走 `GetSupportBiosLogoV2`，这条回读路径在当前磁盘上的 DLL 与驱动之间存在请求号不匹配。
2. **驱动传输。** `SetBiosLogoV2`（`Util.dll` 的 `0x1800a8d70`）验证 BMP 后，将图像送到 `\\.\HNOs2EcX64`。`HNOs2Ec10x64.sys` 的 Logo 写入处理函数（`0x140001000`）用 `IoWMIOpenBlock` 和 `IoWMIQueryAllData` 找到上述 GUID 的 WMI 实例，再调用 `IoWMIExecuteMethod` 的方法 `1` 获取缓冲区位置和容量。图像通过头部检查且能装入缓冲区时，驱动通过 `MmMapIoSpace` 映射该区，复制图像后解除映射。
3. **固件提交。** 驱动返回成功后，`SetBiosLogoV2` 再经 `ROOT\WMI` 请求固件提交。本机先前导出的 `SSDT16`（`WmiTable`）把 GUID 注册到 `\_SB.WMI1` 的对象 `AA`。`WMAA` 的方法 `1` 将 Logo 查询派发给 DSDT 的 `GLGO`，将提交派发给 `SLGO`。两者都把请求交给 `HSMI` 并返回 `DAOU`，因此实际缓冲区参数和提交结果取决于运行时固件回包。

## 固件如何保存和显示自定义 Logo

1. `W01SmbiosOverride` 从 SMBIOS Type 11 第一条 OEM 字符串取第 10 个字符（RVA `0x8fa`）。仅当它为 ASCII `2` 时，才设置一字节的 UEFI 变量 `W01CustomizedLogoSmbiosFlag`（RVA `0xa50`）。该变量使用启动服务和运行时访问属性，每次启动由固件建立。当前 Linux 的 efivarfs 列出了同一厂商 GUID 下的其他 `W01` 变量，未枚举到此支持变量。
2. `WmiCallbackSmm` 注册 `HSMI` 使用的软件 SMI（RVA `0x180c`）。初始化（RVA `0x1e5c`）读取支持变量，并从 Flash Device Map 找到 512 KiB 的自定义 Logo 区域。只有支持标志、区域地址和长度有效时，固件才按该长度分配 `EfiRuntimeServicesData` 缓冲区。查询和设置处理函数（RVA `0x20e0`、`0x1f3c`）都检查这些前置条件。查询会先清空暂存区，若 `W01CustomizedLogo` 已开启，则把已保存的内容复制到暂存区，再返回地址和容量（RVA `0x21bf` 至 `0x2245`）。ACPI 的 `HNVS` 负责交换命令和回包。
3. 启用时，写入处理函数对暂存的 BMP 检查 `BM` 签名，以 `bfOffBits + biSizeImage` 计算要保存的长度，并检查它能装进自定义区域。原厂 24 位预设的这两个字段相加恰好是 164,180 字节。固件先清除当前自定义图的使用标记，再通过固件协议擦除、写入并比对保存的数据，最多尝试三次，比对成功后才将非易失变量 `W01CustomizedLogo` 置为 `1`。
4. 启动时 `BadgingServiceDxe` 从同一自定义区域读取图像，并检查支持标志和 `W01CustomizedLogo`（RVA `0x20cc`、`0x2420`）。恢复默认的分支清空运行时暂存并将 `W01CustomizedLogo` 置 `0`，于是启动时选择原厂图。自定义区域与固件里单独标为 `Logo` 的原厂图区域分开。

| 固件模块 | FFS GUID |
| --- | --- |
| `W01SmbiosOverride` | `7588e878-b703-4cd8-8f9c-ef12b606a39f` |
| `WmiCallbackSmm` | `f352092c-e0b3-4237-bbe8-41110791545b` |
| `BadgingServiceDxe` | `98674579-0876-1831-2722-b31611135f92` |

以上写入和恢复行为来自已核对版本的固件镜像，实机仅做了只读查询。固件可在多个前置条件不满足时返回相同的零回包，本机的 SMBIOS 标志和未枚举到支持变量都与其中的支持检查吻合。

## Windows 查询对照

`HNOs2Ec10x64.sys` 在 `0x14000115c` 至 `0x140001177` 以方法 ID `1` 发送 8 字节 `06 02 00 00 00 00 00 00`。实例名来自 `IoWMIQueryAllData`，最多在同一实例查询三次。`Util.dll` 的 `GetBiosLogoAddressV2` 则经 `OemWMIMethod.OemWMIfun` 调用 `HWMI_0`，发送同样以 `06 02` 开头、剩余全零的 64 字节输入。当前 Linux 查询采用 DLL 的输入长度。离线 `WMAA` 在方法 `1` 下按输入前两字节选中 `GLGO`，没有使用实例编号 `Arg0`。Linux 已对两个枚举实例和两种长度分别实测。

`WMAA` 返回两个缓冲区，前 4 字节是封装字段，后面是 256 字节的 `DAOU`。Windows DLL 直接读取 `u8Output` 中偏移 `0` 的状态字节、偏移 `1` 的容量码和偏移 `2` 的小端 32 位地址。Windows 内核驱动及 Linux 使用带 4 字节前缀的封装，容量和地址分别位于偏移 `5`、`6`。本机回包 `00 00 00 00 01 00 00 00 00 00` 解析为状态 `1`、容量码 `0`、地址 `0`。

容量码 `0` 在 DLL 中使 `GetBiosLogoAddressV2` 将大小置零并返回 `3`。Windows 驱动只接受容量码 `1` 至 `5`，其余值会重试，第三次仍无有效容量时跳过内存映射和 BMP 复制（`0x1400011f4` 跳至 `0x14000127e`），返回最后一次 WMI 调用的 NTSTATUS。因此 IOCTL 可能成功返回，实际没有复制图像。Linux 对零容量、零地址的回包返回 `ENODATA`。两侧的查询参数和字段已对齐，尚未采集同机 Windows 的运行时回包。

## V1 接口排查

已挂载安装中的七份 `Util.dll`，图像设置、恢复、回读和地址查询的导出均带 `V2`。未找到 `SetBiosLogoV1`、无后缀的 `SetBiosLogo` 或对应的回读接口。`PCManagerMainService.exe` 的设置、恢复、状态读取均调用 V2，未发现 V1 回退。无后缀的 `IsSupportBiosLogo` 和 `GetSupportBiosLogoValue` 读取 SMBIOS 能力标志，供服务判断支持、界面筛选素材使用。

本机 `WMAA` 还分派 `06 03` 到 `SLOG`，该方法固定返回状态 `1`，没有图像操作。相邻的 `06 04` 到 `GLOG`，读取 CMOS 和 EC 的 POST、关机及唤醒记录。驱动中的另一处 `MmMapIoSpace` 复制处理函数 `0x1400012d4` 查询 `06 0E`，该命令在本机分派到读取 EC 数据的 `GPDV`。这些入口没有提供已确认的 Logo V1 回退路径。结论以本机 BIOS 和 C 盘现有安装为限。

## BMP 尺寸和格式

`hn_plugin_logo.dll` 的 `0x180014e20` 在 OEM 标志为 `3` 时，从 `LogoCfg.xml` 选择 `Image_2`。本机对应组的 15 张可替换预设是 `H2_1.bmp` 至 `H2_15.bmp`。Windows 样本来自 C 盘 `Program Files/Honor/BasicService/res/drawable/logo`。

| 样本 | 像素尺寸 | 位深和压缩 | 文件长度 |
| --- | --- | --- | ---: |
| 本机组的 15 张可替换预设 `H2_*.bmp` | 388 × 141 | 24 位 BGR，无压缩 `BI_RGB` | 164,180 字节 |
| 本机组标记为默认的 `H2ho.bmp` | 388 × 141 | 32 位 `BI_RGB`，每像素第 4 字节全为 0 | 218,888 字节 |
| 本机 ACPI BGRT 提供的启动图 | 840 × 163 | 24 位 BGR，无压缩 `BI_RGB` | 410,814 字节 |

Windows 预设均使用 40 字节的 `BITMAPINFOHEADER`，`biPlanes=1`，像素从偏移 54 开始，正高度表示自底向上存储。按本机可替换预设制作，规格为 **388 × 141、24 位 BGR、无压缩、自底向上**，像素每行 1,164 字节。样本在最后一行后还有 2 个零字节，`biSizeImage=164126`，`bfSize=164180`。管家选中默认项时走 `SetDefaultLogoV2`，所以 32 位自定义 BMP 能否写入仍待验证。

驱动在 `0x140001200` 附近检查非空输入、长度 6 至 1,048,576 字节、开头的 `BM`，以及 `bfSize`（文件偏移 `0x02` 的 32 位字段）是否等于传入长度。驱动还要求长度不超过固件缓冲区。容量代码 `1` 至 `5` 对应 128、256、512、768、1024 KiB。**1 MiB 是驱动上限**。本机 `H2_*` 预设需要至少 256 KiB 档。驱动这段未检查 DIB 头、分辨率、位深或压缩，固件对其他图像规格的接受范围仍待验证。

## 回读接口

- **Windows 的 DLL 有回读设计。** `GetSupportBiosLogoV2`（`0x1800a9940`）先用 `GetBiosLogoAddressV2`（`0x1800a87c0`）经 WMI 查询位置和容量。第三个参数输出固件缓冲区容量。BMP 的实际文件长度另由图像头中的 `bfSize` 提供。管家为此分配了 1 MiB 缓冲区。
- **本机盘上的驱动拒绝该回读请求。** `BasicService/Util.dll` 在 `0x1800a7419` 发出 `0x2241c0`，`PCManager/Util.dll` 的对应调用也使用此值。驱动入口注册的 `IRP_MJ_DEVICE_CONTROL` 分派函数 `0x14000717c` 对它走 `STATUS_INVALID_DEVICE_REQUEST`（`0xc0000010`）。同一分派函数接收 DLL 的 Logo 写入请求。此结果来自两端反汇编，尚未在 Windows 上执行回读。
- **Linux 上已读到 BGRT 的 BMP。** `/sys/firmware/acpi/bgrt/image` 可读取固件通过 BGRT 交给操作系统的启动图，头部声明和实际长度均为 410,814 字节。BGRT 图像经 ACPI 表交给操作系统，荣耀的上传容量则由 WMI 查询返回。

## Linux 首版接口

`magicbookartd_wmi` 在 WMI 方法设备上注册仅 root 可访问的 `/dev/honor-boot-logo`。`info` 查询固件缓冲区容量，并报告回包地址是否落入 ACPI NVS。该项只用于诊断，固件镜像显示 Logo 暂存区由 `EfiRuntimeServicesData` 分配。用内核动态调试可查看查询返回的范围。

按[键盘背光驱动的加载步骤](keyboard-backlight.md#linux-led-驱动)加载新版模块，构建 `magicbookartd` 后可运行以下检查。

```bash
sudo ./target/debug/magicbookartd boot-logo info
sudo ./target/debug/magicbookartd boot-logo validate /path/to/H2_1.bmp
```

`validate` 把 BMP 暂存到同一个打开的文件描述符中，只检查图像结构。驱动最多接受 1 MiB 的暂存数据，验证文件长度、40 字节 DIB 头、24 位无压缩格式、正宽高及像素数据边界。关闭文件描述符后释放暂存。

在 Arch Linux `7.3.7-arch1-1` 上临时换载新版模块，实测字符设备权限为 `0600 root:root`，原厂 `H2_1.bmp` 通过校验，背光亮度和上限在换载前后均为 `2`。两个 WMI 实例分别用 Windows 驱动的 8 字节输入和 DLL 的 64 字节输入查询，重复三轮均收到 260 字节回包，起始 10 字节为 `00 00 00 00 01 00 00 00 00 00`。容量代码和地址都为零，`info` 返回 `ENODATA`。目前缺少可用于自定义 Logo 提交的固件缓冲区。测试结束后已恢复原模块。

`sudo ./target/debug/magicbookartd boot-logo reset` 复现 `SetDefaultLogoV2` 的 WMI 请求，向 `SLGO` 发送 64 字节缓冲区，开头为 `06 01 DE`，其余字节为零。调用方无需提供 BMP，固件在进入恢复分支前仍会检查支持标志和暂存区。已验证构建，尚未在本机执行恢复命令。

## 复核

使用 Ghidra 及 `llvm-objdump` 分析挂载盘上的 PE 文件，用 `iasl -d` 反编译本机先前导出的 DSDT 和 SSDT16。文中地址为这些 PE 文件的虚拟地址。下列命令可核对当前 Linux 的 BIOS 版本、WMI 接口、BGRT 图像和第一条 Type 11 OEM 字符串，最后一条需要 root。

```bash
cat /sys/class/dmi/id/bios_version
cat /sys/bus/wmi/devices/ABBC0F5B-8EA1-11D1-A000-C90629100000-*/{guid,object_id,instance_count}
file /sys/firmware/acpi/bgrt/image
sudo dmidecode --oem-string 1
```

| Windows 样本路径（相对 C 盘） | SHA-256 |
| --- | --- |
| `Program Files/Honor/BasicService/PCManagerMainService.exe` | `f9b25fbbc464640daafaae1926fb643906e3dca981009e031a2601ba29b59809` |
| `Program Files/Honor/BasicService/Util.dll` | `79397ef4b82f7efd6aa54e1d9ce759b3e238bfcf77ee0af872a362e97b8f7120` |
| `Program Files/Honor/PCManager/HNOs2Ec10x64.sys` | `ebcb856723bd023c7ecb40fc71b3ff2ed3795fa08313f397569866167655dadf` |
| `Program Files/Honor/PCManager/plugins/hn_plugin_logo.dll` | `92c16d1e9c2415b21812c639eeb810b570252e5ed61b9804b5df110f0585aaef` |
