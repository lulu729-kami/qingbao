# EntryList

## 用途

中间栏：标题、搜索、媒体筛选、当前订阅信息、条目列表、加载与空状态。

## Props

| Prop | 类型 | 说明 |
| --- | --- | --- |
| `heading` / `subtitle` | `string` | 当前视图标题与说明 |
| `entries` | `Entry[]` | 列表数据 |
| `selectedId` | `string` | 当前选中条目 |
| `loading` / `loadingMore` | `boolean` | 首屏 / 增量加载 |
| `hasMore` | `boolean` | 是否显示「加载更多」 |
| `error` | `string` | 顶部错误条 |
| `desktop` | `boolean` | 非 Tauri 环境禁用刷新 |
| `activeSource` | `Subscription` | 显示上次更新时间、直达原站开关 |
| `onSearchChange` / `onMedia` / `onRefresh` / `onToggleLink` / `onLoadMore` / `onDelete` | 回调 | 由 `App.jsx` 注入 |

## 结构

```
section.inbox
├── header           标题 + 刷新
├── .search          原生 input（无边框，透明背景）+ Kbd
├── .filter          TabList 媒体筛选
├── .source-info     更新时间 / 直达原站 / 移除
├── .scroll          条目列表
├── Button           加载更多
└── footer           计数
```

## 示例

```jsx
<EntryList
  heading="全部内容"
  subtitle="共 128 条"
  entries={entries}
  selectedId={selectedEntry?.id}
  loading={loading}
  hasMore={hasMore}
  desktop={desktop}
  onSearchChange={setSearch}
  onMedia={setMediaType}
  onRefresh={() => refresh()}
  onLoadMore={() => loadMore()}
/>
```

## 注意

- 搜索框是原生 `<input>`，必须显式 `background: transparent`，否则深色模式下会出现浏览器默认灰底。
- 列表滚动只发生在 `.scroll`，页面本身不滚。
