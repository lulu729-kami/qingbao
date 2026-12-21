# TabList

## 用途

视图切换与分段筛选。mudu 用它做「推荐来源 / 手动添加」和「全部 / 文章 / 视频 / 音频」。

## 导入

```jsx
import { TabList, Tab } from "@astryxdesign/core/TabList";
```

## Props

| Prop | 说明 |
| --- | --- |
| `value` / `onChange` | 当前选中值；回调直接给新值 |
| `size` | `"sm"` |
| `layout` | `"fill"` 让标签等分容器宽度 |
| `hasDivider` | 底部细分隔线 |
| `Tab` 的 `value` | 唯一标识 |
| `Tab` 的 `label` | 文案 |
| `Tab` 的 `icon` | 可选前置图标 |

## 示例

```jsx
<TabList value={form.mode} onChange={(value) => patch({ mode: value })} size="sm" layout="fill">
  <Tab value="catalog" label="推荐来源" />
  <Tab value="manual" label="手动添加" />
</TabList>
```

## 约束

- 只放 2–4 个标签。类型选择超过 4 项时改用 `Selector`（例如订阅类型有 6 种）。
- 不要用 TabList 做导航；侧栏导航用 `Sidebar` 的按钮列表。
- 选中态由 Astryx 维护，不要自己加 `active` 类。

## 可访问性

Astryx 渲染为带 `aria-pressed` 的按钮组，键盘可用 Tab 进入、方向键切换。
