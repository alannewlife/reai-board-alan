<h1 align="center"><img src="docs/assets/brand-cover.svg" alt="ReAI Board Alan Edition" width="960"></h1>

ReAI Board Alan Edition 是基于 ReAI 官方 SDK 开发的独立 macOS 配套桌面应用。

探索 AI 时代更高效的人机交互方式。

[ReAI Vibe Board 硬件官网](https://ai-board.reai.com/zh)

## 主要功能

- **自定义单键、组合键和拨杆档位。** 按键、旋钮按下和旋转都可以映射到快捷键、媒体键或滚动。组合键可以直接在实体键盘上录入，YOLO、CHAT、PLAN 三档可以各用一套键位。
- **按应用自动切换键位。** 新建一个应用方案，关联几个应用，再为它单独改键，没改的沿用默认键位。比方说给浏览器建一个方案，按 `NEW` 新建标签页，按 `TAB` 切到下一个，按住 `ACTION` 再按 `TAB` 切回上一个。切到别的应用，键盘就用回默认键位。
- **转动旋钮选中文字。** 把旋钮左右转映射为方向键，再设置一个「按住选择」键。按住它转动旋钮，就能逐字扩展或缩小选区，像用鼠标拖选一样。也可以设为「选择开关」，点一下开始选，再点一下结束。
- **转动旋钮阅读回答。** 把旋钮左右转映射为「滚动」，AI 还在写的时候就能往上翻已经生成的内容。可以滚鼠标下面的内容，也可以滚最前面窗口里输入框上方的正文——鼠标停在哪里都行，不用点一下正文，输入框的焦点、光标、选区和没发出去的文字都保持原样。慢速、标准、快速三档，每格滚动 40 / 100 / 300 px。
- **把板载麦克风用作系统输入。** 安装虚拟麦克风驱动后，就可以在支持选择音频输入的 macOS 应用里使用键盘麦克风。
- **随时查看设备状态。** 支持 USB 和蓝牙，窗口显示连接、固件、电量和拨杆档位。应用常驻菜单栏，按 `⌃⌥⌘A` 唤出窗口，再按一次收起。

## 界面预览

**浅色界面**

![浅色界面的键位和旋钮面板](docs/assets/preview-light.png)

<details>
<summary>深色界面</summary>

![深色界面显示蓝牙已连接、麦克风送声中和当前 CHAT 档位](docs/assets/preview-dark.png)

</details>

**演示视频 · 3 分 45 秒**

https://github.com/user-attachments/assets/ba7ea911-7469-4e42-a31e-85594c80304d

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
