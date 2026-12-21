# SourceCatalog

## 用途

推荐订阅源目录：搜索、分类筛选、来源卡片、一键选中。

## Props

| Prop | 说明 |
| --- | --- |
| `sources` | 来源数组（title / description / category / kind / url / note） |
| `busy` | 添加进行中，禁用所有按钮 |
| `onSelect` | 选中来源，回填表单 |

## 结构

```
.catalog
├── TextInput        搜索
├── .categories      分类按钮组
├── .result-count    「N 个来源可选」
└── ul.sources > li  来源卡片 + Badge + 选择按钮
```

## 注意

- 分类按钮是原生 `<button>`，选中态用 `.active`，不要用 Astryx Button（会过大）。
- 来源列表不再单独滚动，滚动交给对话框内容区。

## 示例

```jsx
<SourceCatalog sources={sources} busy={busy} onSelect={selectSource} />
```
