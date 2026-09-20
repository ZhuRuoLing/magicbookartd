# NTAG I²C 只读布局验证

> 当前入口为 `magicbookartd nfc`，详见 [README](../README.md#nfc-标签-cli)。下文 examples 命令为实测历史记录，对应重复代码已删除。


```sh
cargo build --example ntag_probe
sudo modprobe i2c-dev
sudo ./target/debug/examples/ntag_probe --read
```

操作前将手机移开 NFC 区域，避免射频侧访问与 I²C 读指针事务同时发生。

程序从本机 `i2c-NTAG0001:00` 的 sysfs 父节点确定适配器，只访问 ACPI 声明的 7-bit 从机地址 0x57。不扫描共享总线，不使用 I2C_SLAVE_FORCE。

验证事务：

1. 写 `00 0c` 两字节地址指针，结束事务；读 4 字节。
2. 只有读到截图中的 `e1 10 6d 00` 才继续。
3. 写 `00 10` 两字节地址指针，结束事务；读 16 字节。
4. 对照截图检查 `03 8c 91 01 33 55 04` 前缀。

预期第二项完整数据：`03 8c 91 01 33 55 04 77 77 77 2e 68 69 68 6f 6e`。

“只读”指不发送存储写入数据；I²C 读取仍需写地址指针。两字节指针格式由驱动两字节写入放行规则、16 字节数据分块和 NDEF 哈希位置共同推导，尚待本工具实测。工具不写 CC、锁位、配置寄存器或 NDEF payload。

原驱动分别使用 WdfIoTargetFormatRequestForWrite/Read，未见组合 sequence 请求，因此第一轮采用 STOP 分隔的写指针/读事务。若失败，不自动尝试不同地址宽度或批量探测；返回现场信息后再判断。

本程序是硬件逆向阶段的 example，不是常驻 daemon 功能。读取失败、短传输、内容不匹配均非零退出。

## 实机结果

用户执行 `--read` 后返回：

```text
000c: e1 10 6d 00
0010: 03 8c 91 01 33 55 04 77 77 77 2e 68 69 68 6f 6e
```

与截图完全一致，确认两字节大端地址和 STOP 分隔的读取可用。这没有确认写入时序或分页限制。

## 主机侧只读备份

```sh
sudo ./target/debug/examples/ntag_probe --backup /tmp/ntag-original-user-area.bin
```

只读取 CC 声明的 872 字节数据区 `0x0010..0x0377`，按最多 16 字节分块，每块读取两次并比较。不读取配置区，不修改任何存储数据；文件使用 create_new，拒绝覆盖。文件是用户数据区原文，不包含 UID/CC/锁位，也不是纯 NDEF 消息（包含 TLV 及未使用区域）。保持手机移开、其他读写程序停止；逐块重复读取不是整个区域的原子快照。

## 完整备份验证与首次写入实验

已读取用户提供的 `/tmp/ntag-original-user-area.bin`：872 字节，SHA256 `b4b4bde11f29e64f59b8f670988fb78308347d379c276667b95578addf46727b`。NDEF 为 140 字节、2 条记录，偏移 142 为 FE 终止符，其后均为零。

实验工具 `examples/ntag_ndef.rs` 提供离线 URL 镜像生成，以及 expected → desired 用户区更新：

```sh
cargo build --example ntag_ndef
./target/debug/examples/ntag_ndef prepare-url https://example.com/ /tmp/ntag-example-user-area.bin
sudo ./target/debug/examples/ntag_ndef apply /tmp/ntag-original-user-area.bin /tmp/ntag-example-user-area.bin
# 成功写入并手机验证之后，恢复一碰传：
sudo ./target/debug/examples/ntag_ndef apply /tmp/ntag-example-user-area.bin /tmp/ntag-original-user-area.bin
```

写入会暂时替换一碰传内容，手机应读到一个网址记录。准备镜像不访问硬件；apply 校验 CC，连续两次读取整区并与 EXPECTED 比较，随后将 NDEF 长度置零，写发生变化的对齐数据块，最后写首块发布新 NDEF。每次写后等待 20ms 并回读，最终核对完整 872 字节。长度为零期间暂时没有有效消息。

16 字节分块来自驱动静态证据，20ms 等待是实验参数，尚未证明所有固件适用。失败立即停止，不自动重试写入；中断或失败后数据可能处于部分更新状态，此时正常恢复命令可能因 EXPECTED 不匹配而拒绝。保留错误信息和原备份，可用手机备份恢复 NDEF，或分析实际内容后再决定恢复方式。不要强行重跑或改锁位。

操作过程中将手机移开，成功退出后再用手机读取。主机核对成功不代替手机射频验证。工具不改 UID、CC、锁定/配置区域，也不宣称任意 NTAG 型号模拟。

## 实验结果：写入与恢复均成功

用户确认已成功将标签改为测试网址，并随后确认已恢复原内容。至此完成本机 Linux I²C 通用 NDEF 写入、手机侧确认和原用户区恢复的实验闭环。

结论限于本机本次测试：两字节大端寻址、16 字节边界分块、每次写后等待 20ms 并回读的流程可用。不能据此保证所有固件或不同芯片均适用。用户区管理无需复现 Windows 驱动的荣耀网址白名单；未测试改写 UID、配置/锁位、任意型号模拟或跨重启持久性。
