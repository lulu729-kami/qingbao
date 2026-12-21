# Reader

## 用途

右侧阅读区：文章正文、阅读进度、翻译、AI 侧栏入口、原文跳转、B 站嵌入。

## Props

| Prop | 类型 | 说明 |
| --- | --- | --- |
| `entry` | `Entry` | 当前条目 |
| `embedEntry` | `Entry` | 内嵌播放（B 站等） |
| `detailLoading` | `boolean` | 正在拉取全文 |
| `desktop` | `boolean` | 桌面能力开关 |
| `busy` | `boolean` | 操作进行中 |
| `onState` / `onExternal` / `onBilibili` / `onAskAi` / `onSettings` | 回调 | 外部动作 |

## 正文排版

- 正文容器类名 `article-body`，全局样式在 `src/app.css`。
- 行内 `code` 使用 `--inline-code-foreground` / `--inline-code-background`：
  浅色 `hsl(24 88% 38%)`，深色 `hsl(27 96% 68%)`，即截图里的橙色关键词。
- 译文节点由 `translate.js` 注入 `.tf-translation`，样式在 `Reader.module.css`，跨模块引用必须保留 `:global(.tf-translation)`。

## 可访问性

- 正文区使用 `<article>`，标题层级从 `h1` 开始。
- 工具栏按钮全部带 `aria-label` 或 `tooltip`。

## 示例

```jsx
<Reader
  entry={selectedEntry}
  embedEntry={embedEntry}
  detailLoading={detailLoading}
  desktop={desktop}
  busy={busy}
  onState={markRead}
  onExternal={openExternal}
  onBilibili={openBilibili}
  onAskAi={openAi}
/>
```
