# magicbookartd

## 简介

`magicbookartd` 是面向 HONOR MagicBook Art 14 的 Linux 硬件工具，提供后台服务和独立 CLI，用于支持触摸板边缘滑条、调整触摸板参数，以及管理内置 NFC 标签。

目前基于型号MRA-XXX的 `TOPS0102 35CC:0104` 触摸板和 `NTAG0001` NFC 设备开发、验证，其他机型及固件版本的兼容性尚未确认。

可拆卸摄像头的 ACPI 字段、收纳状态和朝向实测见[磁吸摄像头调查](docs/camera-acpi.md)。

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

### 输入诊断

```sh
magicbookartd list
magicbookartd capture 60 volume-up captures/volume-up.md
```

采集目标触摸板的 hidraw 和 evdev 输入，保存为 Markdown，不覆盖已有文件。需要对应设备的读取权限。协议及原始记录见 [滑条调查](docs/sliders.md) 和 [captures](captures)。

无参数运行显示帮助；`daemon`、`touchpad`、`nfc` 均提供 `--help`。独立 CLI 命令不读取 daemon 配置。

### 磁吸摄像头通知

默认开启三条通知：已弹出、已收纳、已接入并显示朝向。弹出与收纳由 ACPI WMI 通知触发，磁吸接入由 USB 枚举触发；翻面不单独弹通知，但重新接入时显示新朝向。详见[磁吸摄像头调查](docs/camera-acpi.md)。

摄像头状态读取仅在已验证的 `MRA-XXX`、BIOS `3.05` 上启用。系统服务通过本机套接字将事件传给用户会话，桌面端通过 `notify-send` 发送标准 D-Bus 通知，需安装对应工具（Arch Linux 为 `libnotify`）。文案通过 GNU gettext 跟随会话语言，支持简体中文和繁体中文，缺少翻译时回退到英文原文。

Arch 包安装 XDG 自动启动项，下次登录桌面时生效。当前会话可手动执行 `magicbookartd camera-notify`（无需 sudo；不要与自动启动的实例重复运行）。要关闭此功能，在 daemon 配置中设置 `[camera_notifications]` 下的 `enabled = false` 并重启服务。

### 键盘背光

可选的 C 内核模块将本机键盘背光注册为 Linux 标准 LED，供 UPower 和 GNOME 等桌面使用。桌面只看到关闭、低亮和高亮；硬件自动档回读为关闭。该模块不依赖 `acpi_call` 或 `/dev/mem`，不调整超时。见[构建与加载](docs/keyboard-backlight.md#linux-led-驱动)。

## 项目结构

- `src/main.rs`：按子命令分派到 daemon 或 CLI。
- `src/feature/daemon/`：后台服务、配置、触摸板按键和摄像头事件采集。
- `src/feature/cli/`：触摸板设置、NFC、设备列表、输入采集和会话端 `camera-notify`。
- `src/common/`：摄像头事件协议、GNU gettext 封装，以及共享的触摸板识别和 HID 报文解码。
- `po/`：摄像头通知的 GNU gettext 翻译目录。
- `dkms/`：`magicbookartd_wmi` 内核模块及 DKMS 配置，目前提供键盘背光功能。

## 编译安装

需要 Linux、支持 Rust edition 2024 的 Rust 工具链，以及内核的 hidraw、uinput 和 i2c-dev 支持。

### Arch Linux

在仓库根目录运行 `makepkg -s` 构建 `magicbookartd-git` 和可选的 `magicbookartd-dkms-git`，用 `pacman -U` 安装所需的包。构建时检出 GitHub 的 `main` 分支，版本由提交数和短提交哈希组成。已安装 `magicbookartd` 时，`pacman` 会提示替换旧包。

DKMS 子包需要与目标内核匹配的头文件（如 `linux-headers`）。键盘背光模块构建成功后，重启时由 WMI 设备匹配自动加载。这样 UPower 和 GNOME 可以在登录时发现设备，不必依赖热更新。

### 编译

```sh
cargo build --release
make -C po   # 需要 GNU gettext 的 msgfmt；不构建翻译时通知使用英文

# 检查与测试
cargo test
cargo clippy --all-targets -- -D warnings
```

生成的二进制位于 `target/release/magicbookartd`。

### 安装

```sh
sudo install -m755 target/release/magicbookartd /usr/local/bin/magicbookartd
sudo make -C po install PREFIX=/usr/local

# 首次安装复制配置；升级时保留已经修改过的配置
sudo install -m644 config/magicbookartd.toml /etc/magicbookartd.toml

sudo install -m644 systemd/magicbookartd.service /etc/systemd/system/magicbookartd.service
sudo systemctl daemon-reload

# 可选：自动启动登录用户的摄像头通知进程
sudo install -Dm644 systemd/magicbookartd-camera-notify.desktop /etc/xdg/autostart/magicbookartd-camera-notify.desktop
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

升级旧版时请同时更新二进制和 systemd 文件：当前服务入口为 `magicbookartd daemon`.

## 致谢

- [ZAMBAR：逆向荣耀 Art 14 的压感触摸板](https://zambar.dev/posts/hook-touchpad-of-honor/)：提供触摸板按压灵敏度、震动反馈的 HID 设置协议线索。
