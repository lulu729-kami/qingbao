# Badge / Kbd

## Badge

状态与分类标签。

```jsx
import { Badge } from "@astryxdesign/core/Badge";

<Badge label="视频" variant="neutral" icon={<Video size={11} />} />
```

| Prop | 说明 |
| --- | --- |
| `label` | 文案 |
| `variant` | `neutral` 为默认；语义色只在需要区分状态时使用 |
| `icon` | 可选前置图标，11–12px |

规则：

- Badge 只放短词（≤ 4 字），不放句子。
- 计数用 Badge，排名用序号文本，不要混用。

## Kbd

快捷键提示，例如搜索框右侧的 `Ctrl+K`。

```jsx
import { Kbd } from "@astryxdesign/core/Kbd";

<Kbd keys="Ctrl+K" />
```
