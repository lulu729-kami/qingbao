# Sidebar

## 用途

左侧导航：全部 / 未读 / 收藏 / 稍后看、订阅分组、刷新、主题切换、设置入口。

## Props

| Prop | 说明 |
| --- | --- |
| `views` | 固定视图列表（id / label / icon / count） |
| `activeView` | 当前视图 id |
| `subscriptionId` | 当前订阅 id |
| `library` | 订阅与计数 |
| `refreshing` / `desktop` | 刷新状态与桌面能力 |
| `themeDark` | 主题按钮图标 |
| `onSelect` / `onToggleTheme` / `onRefresh` / `onManage` / `onAdd` / `onSettings` | 回调 |

## 视觉

- 背景使用 `--sidebar`，边框 `--sidebar-border`。
- 选中项背景 `--sidebar-accent`，图标与文字 `--sidebar-accent-foreground`。
- 订阅项右侧未读数使用等宽数字（`font-variant-numeric: tabular-nums`）。

## 示例

```jsx
<Sidebar
  views={views}
  activeView={activeView}
  subscriptionId={subscriptionId}
  library={library}
  refreshing={refreshing}
  desktop={desktop}
  themeDark={themeDark}
  onSelect={selectView}
  onToggleTheme={toggleTheme}
  onRefresh={refreshAll}
  onManage={() => setModal("manage")}
  onAdd={openAdd}
  onSettings={openSettings}
/>
```
