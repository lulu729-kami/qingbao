# EntryCard

## 用途

列表中的单条内容：来源、标题、摘要、时间、徽标、未读点、GitHub Trending 的特殊排版。

## Props

| Prop | 类型 | 说明 |
| --- | --- | --- |
| `entry` | `Entry` | 条目数据（title / summary / url / publishedAt / kind / linkOnly） |
| `rank` | `number` | 榜单序号，0 表示不显示 |
| `selected` | `boolean` | 选中态（左侧高亮条 + 背景） |
| `onSelect` | `(entry) => void` | 点击进入阅读 |

## 徽标规则

| 条件 | 徽标 |
| --- | --- |
| `entry.linkOnly` | 网页 |
| `kind === "video"` | 视频 |
| `kind === "audio"` | 音频 |
| 来源名含 `github trending` | GitHub |

## 示例

```jsx
{entries.map((entry, index) => (
  <EntryCard
    key={entry.id}
    entry={entry}
    rank={ranked ? index + 1 : 0}
    selected={entry.id === selectedId}
    onSelect={onSelect}
  />
))}
```

## 样式

选中态只用 `--accent` 与 `--foreground`，不要引入新颜色。
