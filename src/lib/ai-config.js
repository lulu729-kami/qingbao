export const AI_CONFIG_KEY = "mudu-ai-config-v1";
export const AI_STORE_KEY = "mudu-ai-store-v1";

export const AI_PROTOCOLS = [
  { id: "openai", label: "OpenAI", baseUrl: "https://api.openai.com/v1" },
  { id: "responses", label: "Responses", baseUrl: "https://api.openai.com/v1" },
  { id: "anthropic", label: "Anthropic", baseUrl: "https://api.anthropic.com/v1" },
  { id: "gemini", label: "Gemini", baseUrl: "https://generativelanguage.googleapis.com/v1beta" },
  { id: "systemone", label: "SystemOne", baseUrl: "https://api.openai.com/v1" },
];

export const AI_PRESETS = [
  { label: "OpenAI", apiType: "openai", baseUrl: "https://api.openai.com/v1", model: "gpt-4o-mini", models: ["gpt-4o-mini", "gpt-4o"] },
  { label: "DeepSeek", apiType: "openai", baseUrl: "https://api.deepseek.com/v1", model: "deepseek-chat", models: ["deepseek-chat", "deepseek-reasoner"] },
  { label: "Claude", apiType: "anthropic", baseUrl: "https://api.anthropic.com/v1", model: "claude-sonnet-4-20250514", models: ["claude-sonnet-4-20250514"] },
  { label: "Gemini", apiType: "gemini", baseUrl: "https://generativelanguage.googleapis.com/v1beta", model: "gemini-2.5-flash", models: ["gemini-2.5-flash", "gemini-2.5-pro"] },
  { label: "Ollama 本地", apiType: "openai", baseUrl: "http://127.0.0.1:11434/v1", model: "qwen2.5:7b", models: ["qwen2.5:7b"] },
];

/**
 * @typedef {{
 *   id: string,
 *   name: string,
 *   apiType: string,
 *   baseUrl: string,
 *   apiKey: string,
 *   models: string[],
 *   activeModel: string,
 *   systemPrompt: string
 * }} AiProvider
 *
 * @typedef {{
 *   version: 1,
 *   activeProviderId: string,
 *   providers: AiProvider[]
 * }} AiStore
 *
 * @typedef {{
 *   baseUrl: string,
 *   apiKey: string,
 *   model: string,
 *   apiType: string,
 *   systemPrompt: string
 * }} AiConfig
 */

export function makeProviderId() {
  if (typeof globalThis.crypto?.randomUUID === "function") {
    return globalThis.crypto.randomUUID();
  }
  return `prov-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 7)}`;
}

/**
 * @param {Partial<AiProvider>} [overrides]
 * @returns {AiProvider}
 */
export function createProvider(overrides = {}) {
  const activeModel = typeof overrides.activeModel === "string" && overrides.activeModel.trim()
    ? overrides.activeModel.trim()
    : "gpt-4o-mini";
  const rawModels = Array.isArray(overrides.models) ? overrides.models : [];
  const models = [...new Set([activeModel, ...rawModels].map((m) => String(m).trim()).filter(Boolean))];
  return {
    id: typeof overrides.id === "string" && overrides.id.trim() ? overrides.id : makeProviderId(),
    name: typeof overrides.name === "string" && overrides.name.trim() ? overrides.name.trim() : "默认供应商",
    apiType: typeof overrides.apiType === "string" ? overrides.apiType : "openai",
    baseUrl: typeof overrides.baseUrl === "string" ? overrides.baseUrl : "https://api.openai.com/v1",
    apiKey: typeof overrides.apiKey === "string" ? overrides.apiKey : "",
    models,
    activeModel,
    systemPrompt: typeof overrides.systemPrompt === "string" ? overrides.systemPrompt : "",
  };
}

/** @param {typeof AI_PRESETS[number]} preset @returns {AiProvider} */
export function createProviderFromPreset(preset) {
  return createProvider({
    name: preset.label,
    apiType: preset.apiType,
    baseUrl: preset.baseUrl,
    apiKey: "",
    models: preset.models,
    activeModel: preset.model,
    systemPrompt: "",
  });
}

/** @returns {AiStore} */
export function loadAiStore() {
  try {
    const rawStore = globalThis.localStorage?.getItem(AI_STORE_KEY);
    if (rawStore) {
      const parsed = JSON.parse(rawStore);
      if (parsed && Array.isArray(parsed.providers) && parsed.providers.length > 0) {
        const providers = parsed.providers.map((p) => createProvider(p));
        const activeExists = providers.some((p) => p.id === parsed.activeProviderId);
        return {
          version: 1,
          activeProviderId: activeExists ? parsed.activeProviderId : providers[0].id,
          providers,
        };
      }
    }
    const legacyRaw = globalThis.localStorage?.getItem(AI_CONFIG_KEY);
    if (legacyRaw) {
      const legacy = JSON.parse(legacyRaw);
      const migrated = createProvider({
        name: "我的模型配置",
        apiType: legacy.apiType || "openai",
        baseUrl: legacy.baseUrl || "https://api.openai.com/v1",
        apiKey: legacy.apiKey || "",
        activeModel: legacy.model || "gpt-4o-mini",
        models: legacy.model ? [legacy.model] : ["gpt-4o-mini"],
        systemPrompt: legacy.systemPrompt || "",
      });
      return {
        version: 1,
        activeProviderId: migrated.id,
        providers: [migrated],
      };
    }
  } catch {}

  const initial = createProviderFromPreset(AI_PRESETS[0]);
  return {
    version: 1,
    activeProviderId: initial.id,
    providers: [initial],
  };
}

/** @param {AiStore} store */
export function saveAiStore(store) {
  try {
    globalThis.localStorage?.setItem(AI_STORE_KEY, JSON.stringify(store));
  } catch {}
}

/** @param {AiStore} store @returns {AiProvider} */
export function getActiveProvider(store) {
  return (
    store.providers.find((p) => p.id === store.activeProviderId) ??
    store.providers[0]
  );
}

/** @param {AiStore} store @returns {AiConfig} */
export function getActiveAiConfig(store) {
  const provider = getActiveProvider(store);
  return {
    baseUrl: provider.baseUrl,
    apiKey: provider.apiKey,
    model: provider.activeModel,
    apiType: provider.apiType,
    systemPrompt: provider.systemPrompt || "",
  };
}
