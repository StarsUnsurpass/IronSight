# IronSight

一款基于 Rust 开发的终端系统监控工具，适用于 Windows，灵感来自 `btop` 和 `htop`。

## ✨ 功能特性

- **Dashboard (仪表盘)**: 深度参考 `btop` 审美。提供 **Per-Core CPU 负载条**、实时网络下行/上行双向波形图、以及高对比度内存统计。
- **Sensors (传感器)**: 硬件底层追踪。通过 C# 桥接直观展示 CPU 各核心/封装温度、**电压、功耗、时钟频率**、GPU 温度、以及风扇转速（带可视化进度条）。
- **GPU (显卡)**: NVIDIA/AMD GPU 深度监控。VRAM 使用率、引擎负载（3D/Video）、温度、风扇转速、功耗等完整指标。
- **Power (电源)**: 电池健康度、充放电状态、电源计划管理。支持一键切换高性能/平衡/节能模式。
- **Network (网络分析)**: 实时带宽轨迹、活跃连接列表（协议/地址/状态）、以及集成 LRU 缓存的异步 DNS 反向解析。
- **Disks (磁盘)**: 磁盘分区概览，升级为 **高级磁盘监控**。新增磁盘延迟热力图 (Latency Heatmap)、实时 I/O 波动图 (Sparkline)、以及 SMART 健康度/温度/TBW 监测。支持内置文件浏览器。
- **Processes (进程)**: 现代化交互界面。支持多列排序、实时过滤搜索、以及进程级联终止。
- **Geek Tools (极客工具)**:
  - **Services (服务管理)**: Windows 服务实时监控与控制。支持启动/停止/重启操作，模糊搜索，依赖关系查看。
  - **Boot (启动项)**: 启动项分析器。扫描注册表和启动文件夹，提供影响评估（High/Medium/Low）。

> [!TIP]
> **视觉体验建议**：为了获得最佳的图标显示效果，建议终端使用 **Nerd Fonts** 系列字体（如 *JetBrainsMono Nerd Font*）。

## 📦 依赖要求

### 构建依赖
- [Rust 工具链](https://rustup.rs/) (1.70+)
- Windows 10/11（完整功能）或 Linux/macOS（基础功能）

### 运行时依赖（可选但推荐）
- **[LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor)**: 获取完整的 CPU/GPU 温度和风扇转速数据
- **nvidia-smi**: NVIDIA GPU 温度监控（NVIDIA 驱动自带）

### Rust 依赖库
| 库名 | 版本 | 用途 |
|------|------|------|
| ratatui | 0.29.0 | TUI 框架 |
| crossterm | 0.28.1 | 终端控制 |
| sysinfo | 0.32.0 | 系统信息获取 |
| wmi | 0.13.0 | Windows WMI 查询 |
| tokio | 1.0 | 异步运行时 |
| chrono | 0.4 | 时间处理 |

## 🚀 安装与运行

### 从源码构建

```powershell
# 克隆仓库
git clone https://github.com/yourusername/ironsight.git
cd ironsight

# 开发模式运行
cargo run

# 或构建 Release 版本
cargo build --release

# 运行 Release 版本
.\target\release\ironsight.exe
```

### 推荐：以管理员身份运行
为获取完整的 WMI 传感器数据和进程管理权限，建议以管理员身份运行。

## ⌨️ 快捷键

### 全局导航
| 按键 | 功能 |
|------|------|
| `Tab` | 切换到下一个标签页 |
| `Shift+Tab` | 切换到上一个标签页 |
| `q` / `Esc` | 退出程序 |
| 鼠标点击 | 直接点击标签页切换 |

### 快速跳转
| 按键 | 标签页 |
|------|--------|
| `d` | Dashboard (仪表盘) |
| `t` | Sensors (传感器) |
| `g` | GPU (显卡) |
| `e` | Power (电源) |
| `n` | Network (网络) |
| `h` | Disks (磁盘) |
| `p` | Processes (进程) |
| `v` | Services (服务管理) |
| `b` | Boot (启动项) |

### Dashboard (快捷键: `d`)
显示 CPU 使用率、内存/Swap 使用情况和网络流量历史。

### Sensors (快捷键: `t`)
- **CPU Temperatures**: 显示 CPU 各核心温度及最高温度
- **Other Temperatures**: GPU 和其他传感器温度
- **Fan Speeds**: 风扇转速（需要 LibreHardwareMonitor）

### Disks (快捷键: `h`)
| 按键 | 功能 |
|------|------|
| `Enter` | 进入选中的磁盘/目录 |
| `Backspace` | 返回上级目录 |
| `↑/↓` | 导航列表（同时更新下方性能波动图） |
| **Heatmap** | 底部色块实时展示全盘延迟状态 (Green/Yellow/Red) |

### Network (快捷键: `n`)
| 按键 | 功能 |
|------|------|
| `↑/↓` | 浏览活跃连接列表 |
| **DNS** | 后台自动解析 IP 为域名并缓存 |

### Processes (快捷键: `p`)
| 按键 | 功能 |
|------|------|
| `↑/↓` | 选择进程 |
| `F1-F4` | 按 PID/名称/CPU/内存 排序 |
| `/` 或 `s` | 搜索/过滤进程 |
| `k` | 终止选中的进程 |

### Services (快捷键: `v`) - 需要管理员权限
| 按键 | 功能 |
|------|------|
| `/` | 激活模糊搜索（按服务名或显示名过滤） |
| `↑/↓` | 选择服务 |
| `s` | 启动选中的服务 |
| `t` | 停止选中的服务 |
| `r` | 重启选中的服务 |
| **详情面板** | 自动显示二进制路径、PID、依赖关系 |

### Boot (快捷键: `b`)
| 按键 | 功能 |
|------|------|
| `↑/↓` | 浏览启动项列表 |
| **影响评估** | 自动标注 High/Medium/Low 启动影响 |
| **来源追踪** | 显示 HKLM/HKCU/Startup 文件夹来源 |

## 🔧 故障排除

### 没有显示 CPU 温度或风扇转速？

IronSight 现在使用一个专门的 C# 桥接程序 `SensorReader.exe` 来读取硬件传感器数据。

#### 设置步骤：

1. **准备 DLL 文件**
   你需要 `LibreHardwareMonitorLib.dll`。你可以从 [LibreHardwareMonitor Releases](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor/releases) 获取。

2. **放置文件**
   将 `LibreHardwareMonitorLib.dll` 放置在项目根目录或 `scripts/` 目录下。

3. **编译 C# 桥接器** (如果尚未编译)
   在项目根目录下运行以下命令（需要安装 .NET Framework 4.7.2+）：
   ```powershell
   csc.exe /r:scripts\LibreHardwareMonitorLib.dll /out:scripts\SensorReader.exe scripts\SensorReader.cs
   ```

4. **以管理员身份运行**
   这是读取物理底层数据（如 CPU 各核心温度）的必要条件。
   ```powershell
   cargo run --release
   ```

#### 目录结构：
```
IronSight/
├── scripts/
│   ├── SensorReader.cs        # 桥接器源码
│   ├── SensorReader.exe       # 编译后的桥接程序
│   └── LibreHardwareMonitorLib.dll
├── src/
└── Cargo.toml
```

### NVIDIA GPU 温度
NVIDIA GPU 温度通过 `nvidia-smi` 自动读取（需要安装 NVIDIA 驱动）。

## 📄 许可证

MIT License
