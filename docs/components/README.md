# mudu 组件库

mudu 的前端由两层组成：

1. **Astryx（`@astryxdesign/core`）**：按钮、输入框、对话框、标签页、开关、徽标等基础控件。
2. **业务组件（`src/lib/components/*.jsx`）**：把 Astryx 控件组合成侧栏、列表、阅读器、总览卡片等应用级模块。

样式规则：

- 颜色、圆角、滚动条一律读取 `src/styles/design-tokens.css` 里的 CSS 变量。
- 布局写在组件的 CSS Module（`*.module.css`）里，不进 Design Token。
- 能用 Astryx 的 prop 解决的，不写自定义 CSS。
- 禁止在组件里写 `#rrggbb` / `rgb()` 硬编码颜色。

## 组件索引

| 组件 | 文档 | 职责 |
| --- | --- | --- |
| `Button` | [Button.md](./Button.md) | Astryx 按钮的使用规范（variant / size / icon） |
| `AppDialog` | [Dialog.md](./Dialog.md) | 对话框外壳，统一 header / content / footer |
| `TextInput` `Selector` `CheckboxInput` `Switch` | [Form.md](./Form.md) | 表单控件与校验提示 |
| `TabList` | [Tabs.md](./Tabs.md) | 视图切换、筛选、弹窗内的分段选择 |
| `Toast` | [Toast.md](./Toast.md) | 全局轻提示 |
| `Badge` `Kbd` | [Badge.md](./Badge.md) | 状态徽标与快捷键提示 |
| `EntryList` | [EntryList.md](./EntryList.md) | 中间栏：搜索、筛选、列表状态 |
| `EntryCard` | [EntryCard.md](./EntryCard.md) | 单条内容的列表行 |
| `Reader` | [Reader.md](./Reader.md) | 阅读区：正文、翻译、AI、原文跳转 |
| `Sidebar` | [Sidebar.md](./Sidebar.md) | 左侧导航与订阅列表 |
| `Overview` `OverviewCard` | [Overview.md](./Overview.md) | 总览模式：卡片网格、拖拽、尺寸调整 |
| `SourceCatalog` | [SourceCatalog.md](./SourceCatalog.md) | 推荐订阅源目录 |
| `AiPanel` `AiSettingsDialog` | [Ai.md](./Ai.md) | AI 问答面板与模型配置 |

## 目录约定

```
src/lib/components/
  Foo.jsx          业务组件
  Foo.module.css   该组件的布局样式（可选）
docs/components/
  Foo.md           组件文档（用途 / Props / 示例 / 可访问性）
```

## CLI

```powershell
npm run ui -- list             # 组件清单 + 文档/样式是否齐全
npm run ui -- docs Reader      # 在终端里看文档
npm run ui -- tokens           # 打印 Design Token 分组
npm run ui -- add ChartCard    # 生成 jsx / module.css / md 三件套
npm run ui -- check            # CI 校验：文档、样式、颜色硬编码、token 对称
```

`check` 会在以下情况失败：

- 组件没有对应文档；
- 组件有样式文件缺失；
- CSS Module 里残留 Svelte 的 `:global(.class)`；
- CSS Module 里出现硬编码颜色；
- 浅色主题定义了、深色主题没定义的 token。
