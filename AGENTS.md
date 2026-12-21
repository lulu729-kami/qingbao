# AGENTS.md

## 当前版本（2026-12-03 替换）
本目录已按用户要求使用 `新版/mybook` 的 2026-12-02 交接版本替换。
当前技术栈是 **Svelte 5 + Vite 8 + Tauri 2 / Rust**。旧版 React/Astryx 指引不再适用于当前源码。旧 AGENTS.md 和源码保存在相邻的 `mybook-旧版备份-20261203-*` 下。

## 入口与命令
- 先读 `移机开发说明.txt`；前端入口 `src/main.js`、`src/App.svelte`。
- `npm ci`：按锁文件安装依赖。
- `npm run check`、`npm run build`：交付前必须通过。
- `node --conditions=browser --test scripts/news-layout.test.mjs scripts/overview-integration.test.mjs`：交接指定的基础测试。
- 其他 DOM 测试需要 jsdom，可用 TRANSLATION_TEST_DEPS 指向独立测试依赖目录。

## 桌面版本交付
**当前以 `npm run build:desktop` 为准。** 它先完整编译包含榜单及旧功能的原生后端，再嵌入新版界面，输出到 `release/暮读-修复版-20261203/`。原生编译保留 `handoff/classic-dist/` 的经典界面，配置在 `src-tauri/tauri.native-base.conf.json`。
原始 `handoff/reader-base.exe` 缺少榜单原生命令，不能再用它交付新版。`handoff/reader-native-base.exe` 是本地重新编译、尚未嵌入新版界面的基底。不要把已经嵌入过新版界面的 EXE 再作为 --original。
`src-tauri/target/release/mudu.exe` 是原生编译中间产物；用户入口是根目录 `暮读.exe` 与桌面快捷方式。部署前关闭运行实例，保留同目录 `WebView2Loader.dll`。
后端保留旧版 cctv/linuxdo/AI/订阅管理及数据库 v5 兼容能力，合入 bilibili_rank、NewsHub 和新版独立 Reader 代理配置。新增命令必须同时检查 handler、build.rs AppManifest、main-only library 权限及原生 ACL 测试，不能只看前端模拟测试。

## 约束
- 保留紧凑布局、图标操作、标题阅读、日期/正文折叠、英文 RSS 自动双语、B 站涨粉榜和原界面入口。
- 不修改 Clash，不照抄旧机器代理端口或 E: 盘工具链配置。
- 不打印、上传或分发 `phone_ssh_key_ed25519`、API Key、数据库内容或本机具体订阅配置。
- 应用标识保持 `com.mudu.reader`，使用现有本机数据。更新前先做本地备份。
- `新版/` 是原始交接包，保持不变以便核验。旧 `legacy-svelte/`、`docs/components/` 不参与本版构建。
