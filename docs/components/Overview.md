# Overview / OverviewCard

## 用途

总览模式：可拖拽、可调整尺寸的信息卡片墙。

## Overview Props

| Prop | 说明 |
| --- | --- |
| `library` / `cards` | 订阅数据与卡片布局 |
| `desktop` / `refreshing` / `revision` | 运行状态 |
| `onCardsChange` | 布局变化后持久化 |
| `onOpen` / `onOpenView` / `onAddSubscription` | 打开条目、视图、添加订阅 |

## OverviewCard Props

| Prop | 说明 |
| --- | --- |
| `card` | `{ id, view, subscriptionId, mediaType, type, width, height }` |
| `source` | 订阅对象 |
| `tabs` / `activeTab` | 卡片内多订阅切换 |
| `groupUnread` | 聚合未读数 |
| `dragging` | 拖拽态 |
| `onRemove` / `onMoveKey` / `onPointerDown` | 交互回调 |

## 交互约束

- 拖拽只认卡片头部与拖拽手柄，避免误触内部按钮。
- 键盘可用方向键移动卡片，必须保留。
- 卡片圆角用 `--radius-lg`，阴影只允许 `color-mix(in srgb, var(--foreground) …)`。
- 空态插画由纯 CSS `span` 拼成，不引入图片资源。

## 弹窗

「添加卡片」弹窗直接使用 Astryx `Dialog` + `Layout`，没有套 `AppDialog`，因为它需要自定义的媒体筛选行。

## 示例

```jsx
<Overview
  library={library}
  cards={overviewLayout.cards}
  desktop={desktop}
  refreshing={refreshing}
  revision={overviewRevision}
  onCardsChange={changeOverviewCards}
  onOpen={openEntry}
  onAddSubscription={openAdd}
/>
```
