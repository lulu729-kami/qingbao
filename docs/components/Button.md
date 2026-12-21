# Button

## 用途

所有可点击动作都走 Astryx `Button`。mudu 不再维护自己的按钮类名。

## 导入

```jsx
import { Button } from "@astryxdesign/core/Button";
```

## Props

| Prop | 类型 | 说明 |
| --- | --- | --- |
| `label` | `string` | 必填。按钮文案，同时也是无障碍名称 |
| `variant` | `"primary" \| "secondary" \| "ghost" \| "destructive"` | `primary` 用于页面主动作，同一屏最多一个 |
| `size` | `"sm" \| "md" \| "lg"` | mudu 默认用 `sm` |
| `icon` | `ReactNode` | 前置图标，尺寸 13–16 |
| `endContent` | `ReactNode` | 尾部内容（箭头、计数） |
| `isIconOnly` | `boolean` | 只显示图标的方形按钮，必须配 `tooltip` |
| `isDisabled` | `boolean` | 禁用态 |
| `tooltip` | `string` | 图标按钮的悬浮说明 |
| `onClick` | `() => void` | 点击回调 |

## 示例

```jsx
<Button
  label="刷新消息"
  variant="secondary"
  size="sm"
  icon={<RefreshCw size={13} />}
  isDisabled={!desktop || refreshing}
  onClick={onRefresh}
/>

<Button
  label="移除此订阅"
  variant="ghost"
  size="sm"
  isIconOnly
  tooltip="移除此订阅"
  icon={<Trash2 size={14} />}
  onClick={() => onDelete?.(source)}
/>
```

## 可访问性

- `label` 会同时作为可见文案和 `aria-label`，不要只写图标。
- 纯图标按钮必须给 `tooltip`。
- 破坏性操作使用 `variant="destructive"`，不要用自定义红色。

## 常见坑

应用级的 `button { background: transparent }` 重置会盖掉 Astryx 样式。
`src/app.css` 已用 `button:not([class*="astryx-"])` 限定作用域，新增全局按钮规则时请沿用这种写法。
