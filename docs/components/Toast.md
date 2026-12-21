# Toast

## 用途

不打断操作的轻量反馈：刷新完成、备份完成、导入结果、错误提示。

## 用法

```jsx
import { useToast } from "@astryxdesign/core/Toast";

const showToast = useToast();

showToast({
  body: `已刷新 ${count} 个订阅`,
  uniqueID: "mudu-toast",
  collisionBehavior: "overwrite",
});
```

## 规则

- `uniqueID` 固定为 `mudu-toast`，新提示覆盖旧提示，避免堆叠。
- 文案是一句完整的话，不写「成功！」这种半句。
- 需要用户确认或输入的，用 `AppDialog`，不要用 Toast。
- Toast 不承载错误详情；详情放列表顶部的 `.alert` 区。
