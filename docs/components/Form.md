# 表单控件

## 用途

mudu 的表单只用 Astryx 的四个控件，不再手写 `<input>` 外壳。

## 导入

```jsx
import { TextInput } from "@astryxdesign/core/TextInput";
import { Selector } from "@astryxdesign/core/Selector";
import { CheckboxInput } from "@astryxdesign/core/CheckboxInput";
import { Switch } from "@astryxdesign/core/Switch";
```

## 通用 Props

| Prop | 说明 |
| --- | --- |
| `label` | 必填，渲染为 `<label>` 并关联控件 |
| `value` | 受控值 |
| `onChange` | 直接收到新值（字符串 / 布尔），不是事件对象 |
| `size` | `"sm"` 与应用密度一致 |
| `isRequired` / `isOptional` | 生成「必填 / 可选」提示 |
| `isDisabled` | 请求进行中时禁用整段表单 |

## 示例

### TextInput

```jsx
<TextInput
  label="网站或订阅地址"
  type="url"
  value={form.url}
  placeholder="https://example.com/feed.xml"
  onChange={(value) => patch({ url: value })}
  isRequired
  size="sm"
/>
```

### Selector

```jsx
<Selector
  label="订阅类型"
  options={kindOptions.map(({ value, label }) => ({ value, label }))}
  value={form.kind}
  onChange={changeKind}
  isRequired
  size="sm"
/>
```

### CheckboxInput / Switch

```jsx
<CheckboxInput
  label="点开条目直接打开原网页"
  value={form.linkOnly}
  onChange={(checked) => patch({ linkOnly: checked })}
  size="sm"
/>

<Switch
  label="打开文章后自动标记已读"
  description="默认关闭，避免内容从当前视图中消失。"
  value={autoMarkRead}
  onChange={onAutoMarkReadChange}
  labelPosition="end"
  labelSpacing="spread"
/>
```

## 可访问性

- `label` 会自动生成 `id` 并绑定，不要自己拼 `htmlFor`。
- 校验错误写在同一字段下方的提示文本里，不要只变红。
- 一组必须二选一以上的选项用 `Selector`，不要用一排无标签按钮。
