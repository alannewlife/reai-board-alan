<h1 align="center"><img src="docs/assets/brand-cover.svg" alt="ReAI Board Alan Edition" width="960"></h1>

ReAI Board Alan Edition 是为 **ReAI Vibe Board** 制作的独立 macOS 配套应用。

- **改键和旋钮**　把按键、旋钮按下和旋转映射为快捷键、媒体键或 `fn`。
- **组合键和分档**　录制多个键一起按的动作，为 YOLO、CHAT、PLAN 分别设置映射。
- **连接与状态**　支持 USB 和蓝牙，显示连接、固件、电量和拨杆档位。
- **系统麦克风**　把键盘的板载麦克风用作 macOS 音频输入。
- **菜单栏常驻**　支持浅色、深色和跟随系统，可按 `⌃⌥⌘A` 唤出窗口。

## 界面预览

![浅色界面的键位和旋钮面板](docs/assets/preview-light.png)

<details>
<summary>深色界面</summary>

![深色界面显示蓝牙已连接、麦克风送声中和当前 CHAT 档位](docs/assets/preview-dark.png)

</details>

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
