# NewsWorkspace

## 用途

新闻资讯的独立工作台页面。左侧是搜索、快捷视图、数据源分组和来源列表；右侧顶部切换新闻来源，并按时间、排序和列数展示当前来源内容。

## Props

| Prop | 类型 | 说明 |
| --- | --- | --- |
| `library` | `object` | 应用资料库，读取 `folder === "新闻资讯"` 的订阅 |
| `desktop` | `boolean` | 是否为 Tauri 桌面环境 |
| `revision` | `number` | 资料库刷新版本号，变化时重新读取 |
| `onOpen` | `(entry) => void` | 打开条目 |
| `onOpenView` | `() => void` | 在侧边栏模式中查看当前来源全部内容 |
| `onRefresh` | `(id) => void` | 刷新当前来源 |

## 示例

```jsx
<NewsWorkspace
  library={library}
  desktop={desktop}
  revision={overviewRevision}
  onOpen={openOverviewEntry}
  onOpenView={() => openOverviewView({ type: "subscription", subscriptionId: activeNewsId })}
  onRefresh={refresh}
/>
```

## 可访问性

- 来源切换使用 `role="tablist"` / `role="tab"` 与 `aria-selected`。
- 时间与排序按钮使用 `aria-pressed`，键盘可达。
- 空状态、加载状态和错误状态都有文本反馈。
- 左侧栏有独立标签和折叠按钮，折叠状态会本地保存。
