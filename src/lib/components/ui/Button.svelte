<script>
  import { cn } from "../../utils.js";

  let {
    class: className = "",
    variant = "default",
    size = "default",
    type = /** @type {"button" | "submit" | "reset"} */ ("button"),
    children,
    ...rest
  } = $props();
</script>

<button
  {type}
  {...rest}
  class={cn("button", className)}
  class:default={variant === "default"}
  class:secondary={variant === "secondary"}
  class:outline={variant === "outline"}
  class:ghost={variant === "ghost"}
  class:destructive={variant === "destructive"}
  class:link={variant === "link"}
  class:sm={size === "sm"}
  class:lg={size === "lg"}
  class:icon={size === "icon"}
>
  {@render children?.()}
</button>

<style>
  .button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    white-space: nowrap;
    height: 34px;
    padding: 0 15px;
    border-radius: var(--radius-md);
    font-size: 13px;
    font-weight: 500;
    user-select: none;
    transition:
      background 0.15s,
      color 0.15s,
      border-color 0.15s,
      box-shadow 0.15s;
  }
  .button:disabled {
    opacity: 0.5;
    pointer-events: none;
  }
  .button :global(svg) {
    flex-shrink: 0;
  }
  .default {
    background: var(--primary);
    color: var(--primary-foreground);
  }
  .default:hover {
    background: hsl(240 5.9% 10% / 0.9);
  }
  .secondary {
    background: var(--secondary);
    color: var(--secondary-foreground);
  }
  .secondary:hover {
    background: hsl(240 4.8% 95.9% / 0.75);
  }
  .outline {
    border: 1px solid var(--input);
    background: var(--background);
    color: var(--foreground);
  }
  .outline:hover {
    background: var(--accent);
    color: var(--accent-foreground);
  }
  .ghost {
    color: var(--foreground);
  }
  .ghost:hover {
    background: var(--accent);
    color: var(--accent-foreground);
  }
  .destructive {
    background: var(--destructive);
    color: var(--destructive-foreground);
  }
  .destructive:hover {
    background: hsl(0 84.2% 60.2% / 0.9);
  }
  .link {
    height: auto;
    padding: 0;
    color: var(--primary);
    text-decoration: underline;
    text-underline-offset: 4px;
  }
  .sm {
    height: 30px;
    padding: 0 12px;
    gap: 6px;
    font-size: 12px;
    border-radius: var(--radius-sm);
  }
  .lg {
    height: 38px;
    padding: 0 20px;
    font-size: 14px;
  }
  .icon {
    width: 32px;
    height: 32px;
    padding: 0;
  }
</style>
