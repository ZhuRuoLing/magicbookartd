# magicbookartd

## 简介

`magicbookartd` 是面向 HONOR MagicBook Art 14 的 Linux 硬件工具，提供后台服务和独立 CLI，用于支持触摸板边缘滑条、调整触摸板参数，以及管理内置 NFC 标签。

目前基于型号MRA-XXX的 `TOPS0102 35CC:0104` 触摸板和 `NTAG0001` NFC 设备开发、验证，其他机型及固件版本的兼容性尚未确认。

## 功能

### 触摸板滑条

`touchpad_slider` 模块读取触摸板 HID 输入，通过 uinput 发送标准音量、亮度按键，由桌面环境完成调节和 OSD 显示。

- 默认左侧亮度、右侧音量，支持交换左右功能。
- 支持模块启停、设备自动发现和断线重连。
- 收到 SIGINT/SIGTERM 后有序退出。

```sh
magicbookartd daemon
magicbookartd daemon -c /path/to/config.toml
magicbookartd daemon -c /path/to/config.toml --check-config
```

默认配置文件为 `/etc/magicbookartd.toml`：

```toml
[touchpad_slider]
enabled = true
swap_left_right = false
```

修改配置后需重启服务。`swap_left_right = true` 将左侧改为音量、右侧改为亮度，上下方向保持不变。GNOME、KDE 等桌面通常能处理这些标准按键；没有按键处理程序的环境需要自行配置。

### 触摸板参数

```sh
# 按压灵敏度：0 / 1 / 2，不是光标移动速度
sudo magicbookartd touchpad sensitivity 1

# 震动反馈强度：0=低、1=中、2=高，0 不表示关闭
sudo magicbookartd touchpad vibration 2

# 只查看报文，不访问设备
magicbookartd touchpad vibration 2 --dry-run
```

命令直接发送一次硬件设置，无需启动 daemon，不修改配置文件。灵敏度各档位的具体含义、设置在重启或休眠后是否保留，尚未实测确认。详见 [触摸板设置协议](docs/touchpad-settings.md)。

### NFC 标签

通过 I²C 管理内置标签的 NDEF 内容，支持读取、备份、写入网址或 UTF-8 文本，以及恢复用户区。

```sh
sudo magicbookartd nfc read
sudo magicbookartd nfc backup original.bin

sudo magicbookartd nfc write-url 'https://example.com/' --backup before-url.bin
sudo magicbookartd nfc write-text '你好，世界' --backup before-text.bin

sudo magicbookartd nfc restore original.bin --backup before-restore.bin
```

网址或文本写入会替换原有记录。每次写入、恢复前都会保存当前用户区，拒绝覆盖已有备份；写后逐块回读并核对整个用户区。操作时请将手机移开，成功退出后再扫描。

备份为 **872 字节原始用户区**，不是 NFC Tools 导出文件，不包含 UID、CC 或锁位。写入失败可能留下部分更新状态，请保留备份和错误信息。工具不修改 UID、锁位或配置区域，不提供任意 NTAG 型号模拟。

也可离线生成镜像，再通过 `restore` 写入：

```sh
magicbookartd nfc prepare-url 'https://example.com/' url.bin
magicbookartd nfc prepare-text '你好' text.bin
```

通用网址写入、手机读取和恢复原内容已在本机验证；文本编码经过自动测试，尚未单独验证手机显示。详见 [NFC 实验记录](docs/ntag-probe.md) 和 [逆向分析](docs/ntag-reverse-engineering.md)。

### 输入诊断

```sh
magicbookartd list
magicbookartd capture 60 volume-up captures/volume-up.md
```

采集目标触摸板的 hidraw 和 evdev 输入，保存为 Markdown，不覆盖已有文件。需要对应设备的读取权限。协议及原始记录见 [滑条调查](docs/sliders.md) 和 [captures](captures)。

无参数运行显示帮助；`daemon`、`touchpad`、`nfc` 均提供 `--help`。独立 CLI 命令不读取 daemon 配置。

## 编译安装

需要 Linux、支持 Rust edition 2024 的 Rust 工具链，以及内核的 hidraw、uinput 和 i2c-dev 支持。

### 编译

```sh
cargo build --release

# 检查与测试
cargo test
cargo clippy --all-targets -- -D warnings
```

生成的二进制位于 `target/release/magicbookartd`。

### Arch Linux 打包安装

在项目根目录执行：

```sh
sudo pacman -S --needed base-devel rust
makepkg -si
sudo systemctl enable --now magicbookartd.service
```

`PKGBUILD` 使用当前本地源码，构建临时文件放在 `.makepkg/`。软件包安装到 `/usr/bin`，systemd 单元安装到 `/usr/lib/systemd/system`；配置 `/etc/magicbookartd.toml` 通过 pacman 的 backup 机制保留修改。安装不会自动启用服务。项目目前未声明许可证，该打包文件用于本地构建。

### 手动安装

```sh
sudo install -m755 target/release/magicbookartd /usr/local/bin/magicbookartd

# 首次安装复制配置；升级时保留已经修改过的配置
sudo install -m644 config/magicbookartd.toml /etc/magicbookartd.toml

sudo install -m644 systemd/magicbookartd.service /etc/systemd/system/magicbookartd.service
sudo systemctl daemon-reload
```

检查配置并启动服务：

```sh
magicbookartd daemon --check-config
sudo systemctl enable --now magicbookartd.service
journalctl -u magicbookartd.service -f
```

修改配置或更新二进制后执行：

```sh
sudo systemctl restart magicbookartd.service
```

服务默认以 root 运行，以读取 hidraw 并写入 uinput。手动测试时可使用：

```sh
sudo magicbookartd daemon -c config/magicbookartd.toml
```

避免手动实例和系统服务同时运行，否则可能重复发送滑条按键。

### 设备访问

如果缺少对应设备节点，按需加载模块：

```sh
sudo modprobe uinput   # 滑条虚拟按键设备
sudo modprobe i2c-dev  # NFC CLI
```

触摸板参数设置需要目标 hidraw 的写权限；NFC CLI 需要 I²C 设备访问权限。上面的硬件操作示例使用 `sudo`，离线生成镜像、查看帮助和检查配置无需 root。

升级旧版时请同时更新二进制和 systemd 文件：当前服务入口为 `magicbookartd daemon`，不再通过无子命令方式启动。

## 致谢

- [ZAMBAR：逆向荣耀 Art 14 的压感触摸板](https://zambar.dev/posts/hook-touchpad-of-honor/)：提供触摸板按压灵敏度、震动反馈的 HID 设置协议线索。
- [Ghidra](https://github.com/NationalSecurityAgency/ghidra)：用于分析 NFC Windows 驱动。
- [Microsoft Windows Driver Frameworks](https://github.com/microsoft/Windows-Driver-Frameworks)：公开的 WDF 接口定义帮助确认驱动的 I²C 读写路径。
- Linux 输入子系统、hidraw、uinput、i2c-dev，以及 Rust 开源依赖，为实现这些功能提供基础。
