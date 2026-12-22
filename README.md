# 暮读（mudu）

个人 RSS、热榜、学术论文与多源情报聚合桌面阅读器（Svelte 5 + Vite 8 + Tauri 2 / Rust）。

## 主要功能

- **多源订阅与热榜**：支持 RSS / RSSHub、GitHub Releases & Trending、Hacker News、NewsNow 热榜、B 站涨粉榜、CCTV、Linux.do。
- **内嵌浏览与自动双语翻译**：支持 `LINUX DO`、`Hugging Face Papers`（按当前 ISO 周动态打开）以及任意外链网页内嵌浏览与英文自动翻译。
- **统一「我的收藏」独立页**：同步汇总网页收藏（含自动抓取标题、大图/视频预览、摘要与双语翻译）与订阅文章收藏，并持久化至本地 SQLite。
- **本地混合 RAG 与 AI 简报**：父子分块 + BGE 向量 + FTS5 BM25 + RRF 融合（含时效衰减与实体命中重排），支持多源话题聚类与 `N 源共振` 标注。
- **全网深挖（last30days）**：集成 `last30days` 侧边栏工作区，可自由设置近 1 / 7 / 14 / 30 天或自定义天数（1~90 天），支持中文自动转英文检索、双语标题与一键收藏。

## 环境要求

- Node.js 20+
- Rust 工具链（MSVC 或 GNU）与 Windows WebView2
- 可选：Python 3.12+（用于 `last30days` 全网深挖，支持自动识别 `uv` 托管的 Python）

## 常用命令

```powershell
# 安装依赖
npm ci

# 前端类型检查与构建
npm run check
npm run build

# 打包 Windows 桌面端 EXE
npm run build:desktop

# 运行 Rust 单元测试
cargo test --manifest-path src-tauri/Cargo.toml
```

> 说明：打包输出位于 `release/暮读-修复版-20261203/mudu.exe`，运行时需保留同目录下的 `WebView2Loader.dll`。
