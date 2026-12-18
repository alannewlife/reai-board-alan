<h1 align="center"><img src="docs/assets/brand-cover.svg" alt="ReAI Board Alan Edition" width="960"></h1>

ReAI Board Alan Edition 是为 **ReAI Vibe Board** 制作的独立 macOS 配套应用。

## 主要功能

- **自定义单键、组合键和拨杆档位。** 按键、旋钮按下和旋转都可以映射到快捷键或媒体键。组合键可以直接在实体键盘上录入，YOLO、CHAT、PLAN 三档可以各用一套键位。
- **跟随当前应用自动切换快捷键。** 比方说，切到 Microsoft Edge 后，按 `NEW` 新建标签页，按 `TAB` 切到下一个，按住 `ACTION` 再按 `TAB` 切回上一个。离开 Edge 就恢复平常的键位。
- **转动旋钮选中文字。** 把旋钮左右转映射为方向键，再设置一个「按住选择」键。按住它转动旋钮，就能逐字扩展或缩小选区，像用鼠标拖选一样。也可以设为「选择开关」，点一下开始选，再点一下结束。
- **把板载麦克风用作系统输入。** 安装虚拟麦克风驱动后，就可以在支持选择音频输入的 macOS 应用里使用键盘麦克风。
- **随时查看设备状态。** 支持 USB 和蓝牙，窗口显示连接、固件、电量和拨杆档位。应用常驻菜单栏，按 `⌃⌥⌘A` 就能唤出窗口。

## 界面预览

[下载演示视频（MP4，3 分 45 秒，7.6 MB）](https://github.com/alannewlife/reai-board-alan/releases/download/demo-video/reai-board-alan-demo.mp4)

**浅色界面**

![浅色界面的键位和旋钮面板](docs/assets/preview-light.png)

<details>
<summary>深色界面</summary>

![深色界面显示蓝牙已连接、麦克风送声中和当前 CHAT 档位](docs/assets/preview-dark.png)

</details>

**按键设置**

<img src="docs/assets/preview-key-settings.png" width="720" alt="Esc 键设置窗口，选中 CHAT 档，把 Esc 映射为退格">

## 从源码运行

把应用和 [ReAI 官方 SDK](https://github.com/ReAI-com/reai-board-sdk) 克隆到同一个父目录。应用直接使用 SDK 的 `main` 分支，无需修改 SDK。连接硬件需要 macOS、Xcode Command Line Tools、Rust 1.87+、CMake、Node.js 和 pnpm。

```sh
git clone https://github.com/alannewlife/reai-board-alan.git
git clone --branch main https://github.com/ReAI-com/reai-board-sdk.git
cd reai-board-alan
pnpm install --frozen-lockfile
pnpm tauri dev
```

只想在浏览器预览界面，安装前端依赖后运行 `pnpm dev` 即可。

应用源码采用 [MIT 许可](LICENSE)。官方 SDK 保留 [ReAI Team 的原有许可](https://github.com/ReAI-com/reai-board-sdk/blob/main/LICENSE)。

[ReAI Vibe Board 硬件官网](https://ai-board.reai.com/zh)
