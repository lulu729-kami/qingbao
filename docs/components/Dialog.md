# AppDialog / Dialog

## 用途

统一所有弹窗的外壳：标题栏、可滚动内容区、底部操作区、Esc/遮罩关闭、焦点回收。

## 导入

```jsx
import AppDialog from "./AppDialog.jsx";
```

## Props（`AppDialog`）

| Prop | 类型 | 默认 | 说明 |
| --- | --- | --- | --- |
| `open` | `boolean` | `false` | 受控开关 |
| `title` | `string` | — | 标题，显示在 DialogHeader |
| `onClose` | `() => void` | — | 关闭回调（Esc、遮罩、右上角） |
| `width` | `number` | `460` | 像素宽度，窄弹窗 400，表单 460–520 |
| `maxHeight` | `number` | — | 超过后内容区滚动 |
| `purpose` | `"form" \| "info"` | `"form"` | 影响 Astryx 的语义与布局 |
| `closable` | `boolean` | `true` | 处理中可设为 `false`，禁止中途关闭 |
| `footer` | `ReactNode` | `null` | 底部按钮区，通常放取消 + 主操作 |

## 示例

```jsx
<AppDialog
  open={open}
  title="移除订阅"
  width={400}
  purpose="info"
  closable={!busy}
  onClose={onClose}
  footer={
    <>
      <Button label="取消" variant="secondary" size="sm" onClick={onClose} />
      <Button label="移除" variant="destructive" size="sm" isDisabled={busy} onClick={onConfirm} />
    </>
  }
>
  <p>确定移除「{source?.title}」？</p>
</AppDialog>
```

## 结构

```
Dialog
└── Layout
    ├── DialogHeader   title + 关闭按钮
    ├── LayoutContent  唯一滚动容器
    └── LayoutFooter   操作按钮
```

## 可访问性

- Astryx 负责 `role="dialog"`、`aria-modal`、初始焦点和关闭后的焦点回收。
- 不要在弹窗里再包一层自带滚动的容器，否则会出现双滚动条。
- 主操作放在 footer 最右侧，取消在左侧。
