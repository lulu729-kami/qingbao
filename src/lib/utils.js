/**
 * 拼接 class 名，用法仿 shadcn 的 cn：cn("base", cond && "cls", ["a", "b"])
 * @param {...(string | false | null | undefined | Array<string | false | null | undefined>)} parts
 * @returns {string}
 */
export function cn(...parts) {
  return parts.flat(Infinity).filter(Boolean).join(" ");
}
