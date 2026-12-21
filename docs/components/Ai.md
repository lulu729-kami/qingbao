# AiPanel / AiSettingsDialog

## 用途

`AiPanel` 是右侧 AI 问答抽屉，`AiSettingsDialog` 配置接口地址、密钥、模型。

## AiPanel Props

| Prop | 说明 |
| --- | --- |
| `open` | 抽屉开关 |
| `entry` | 当前文章（作为上下文） |
| `config` | `{ baseUrl, apiKey, model, apiType }` |
| `onClose` / `onSettings` | 关闭、打开设置 |

## AiSettingsDialog Props

| Prop | 说明 |
| --- | --- |
| `open` | 开关 |
| `config` | 当前配置 |
| `onSave` | 保存 |
| `onClose` | 关闭 |

## 示例

```jsx
<AiPanel
  open={aiOpen}
  entry={selectedEntry}
  config={aiConfig}
  onClose={() => setAiOpen(false)}
  onSettings={() => setAiSettingsOpen(true)}
/>

<AiSettingsDialog
  open={aiSettingsOpen}
  config={aiConfig}
  onSave={saveAiSettings}
  onClose={() => setAiSettingsOpen(false)}
/>
```

## 行为

- 支持 OpenAI 兼容接口与自定义网关，`apiType` 决定请求路径。
- 「获取模型列表」成功后展开 `.model-list`，点击即回填。
- 流式输出期间禁用发送，按钮显示 `LoaderCircle` + `.spin`。
- 支持展示模型实际返回的推理流：`reasoning_content` / `reasoning` / `thinking` / `thought` 会进入可折叠的「思考过程」区域，正式回答继续显示在下方。模型不返回推理字段时，只显示回答流。
- 密钥只存本地（localStorage），不写入 SQLite，也不进日志。

## 项目上下文

AI 不再只是通用聊天。每次请求前，`src/lib/ai.js` 会把下面三层信息拼进 system prompt：

1. `src/lib/project-context.js`：产品定位、技术栈、目录结构、命令、GitHub 分类规则等可信项目档案。
2. 运行时快照：版本号、订阅数量、分类分布、未读/收藏/稍后看计数；不含 API Key、数据库绝对路径或具体订阅 URL。
3. 最近条目快照：通过 `ai_recent_entries` 取最近 16 条内容的标题、来源、作者、时间、已读状态、摘要与 600 字本地缓存正文片段；不含订阅配置 URL、API Key 或本地路径。
4. 当前内容：当前文章的标题、来源、链接与最多 8000 字本地缓存正文内容。

因此用户问「这个项目是什么」「你用哪个前端框架」「GitHub 日周月榜在哪里」时，助手应基于项目档案回答，而不是说没有材料。问「今天有什么重要文章」「最近有什么值得看的」时，助手会基于最近条目快照挑 3 到 5 条并说明来源与理由。问「总结第 N 篇」时，助手会使用对应编号的正文片段；如果正文未缓存，会明确说只能基于摘要判断。

上下文由 `src/App.jsx` 通过 `configureAiContext()` 注入，避免在 `ai.js` 里耦合 React 状态。
