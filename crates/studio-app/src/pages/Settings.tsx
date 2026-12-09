import { useEffect, useState } from "react";
import { invoke } from "../lib/api";
import { mapBackendError, validateLlmForm, type LlmFormErrors } from "../lib/llm-form";
import { Panel, SectionTitle } from "../components/Cards";
import type { LlmConfigView } from "../types";

/**
 * 设置: the LLM endpoint the optional Quick tier talks to.
 *
 * All three fields live in the DuckDB settings table on this machine. The
 * API key is write-only by construction: the read command has no key field
 * to return, so this form never holds the stored secret — an empty key box
 * means "leave what is stored alone", and only typed text replaces it. The
 * notice above the form is the honest version of what enabling this does:
 * analysis text leaves this machine for the endpoint configured here.
 */
function Settings() {
  const [endpoint, setEndpoint] = useState("");
  const [model, setModel] = useState("");
  const [apiKey, setApiKey] = useState("");
  const [hasKey, setHasKey] = useState(false);
  const [loaded, setLoaded] = useState(false);
  const [saving, setSaving] = useState(false);
  const [savedNote, setSavedNote] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  // 校验前移：错误归位到字段——哪根字段的责任出现在哪根下面，
  // 对不上字段的后端原话才留在横幅里。
  const [fieldErrors, setFieldErrors] = useState<LlmFormErrors>({});

  useEffect(() => {
    let cancelled = false;
    invoke<LlmConfigView>("get_llm_config")
      .then((c) => {
        if (cancelled) return;
        setEndpoint(c.endpoint);
        setModel(c.model);
        setHasKey(c.has_api_key);
        setLoaded(true);
      })
      .catch((e) => {
        if (!cancelled) setError(String(e));
      });
    return () => {
      cancelled = true;
    };
  }, []);

  /** 改动即销错：用户开始改这根字段，这根字段的错就不该还亮着。 */
  function clearError(field: keyof LlmFormErrors) {
    setFieldErrors((prev) => (prev[field] ? { ...prev, [field]: undefined } : prev));
  }

  async function save() {
    const validation = validateLlmForm(endpoint, model);
    if (validation.endpoint || validation.model) {
      setFieldErrors(validation);
      setSavedNote(null);
      return; // 形状不对的表单不出门
    }
    setFieldErrors({});
    setSaving(true);
    setSavedNote(null);
    setError(null);
    try {
      // An empty box sends null, which means "keep the stored key"; only
      // typed text travels, and the reply re-answers whether one exists.
      const c = await invoke<LlmConfigView>("set_llm_config", {
        endpoint,
        model,
        apiKey: apiKey === "" ? null : apiKey,
      });
      setEndpoint(c.endpoint);
      setModel(c.model);
      setHasKey(c.has_api_key);
      setApiKey("");
      setSavedNote("已保存。");
    } catch (e) {
      const mapped = mapBackendError(String(e));
      setFieldErrors(mapped.field ? { [mapped.field]: mapped.banner } : {});
      if (!mapped.field) setError(mapped.banner);
    } finally {
      setSaving(false);
    }
  }

  const inputClass =
    "w-full px-2.5 py-1.5 text-sm rounded-md border border-line-strong bg-surface text-text focus:outline-none focus:border-accent";

  return (
    <div className="space-y-6 max-w-2xl">
      <SectionTitle>设置</SectionTitle>

      <Panel title="LLM 端点（Quick 档：文风描述 / 叙事弧线 / 主题提取）">
        <div className="p-3 mb-4 rounded-lg border border-warn/40 bg-warn/15 text-xs">
          开启后，分析文本将发送给所配置的第三方端点。统计侧的全部结果不经过这里，也不依赖它。
        </div>

        {!loaded && !error && <p className="text-xs text-text-muted mb-3">读取设置中…</p>}

        <div className="space-y-3">
          <label className="block text-xs">
            <span className="text-text-muted">端点（OpenAI 兼容的 /chat/completions 地址）</span>
            <input
              className={inputClass}
              value={endpoint}
              onChange={(e) => {
                setEndpoint(e.target.value);
                clearError("endpoint");
              }}
              placeholder="https://…/v1/chat/completions"
              spellCheck={false}
              aria-invalid={fieldErrors.endpoint ? true : undefined}
              aria-describedby={fieldErrors.endpoint ? "llm-endpoint-error" : undefined}
            />
            {fieldErrors.endpoint && (
              <span id="llm-endpoint-error" className="mt-1 block text-bad">
                {fieldErrors.endpoint}
              </span>
            )}
          </label>
          <label className="block text-xs">
            <span className="text-text-muted">模型名</span>
            <input
              className={inputClass}
              value={model}
              onChange={(e) => {
                setModel(e.target.value);
                clearError("model");
              }}
              placeholder="例如 deepseek-chat"
              spellCheck={false}
              aria-invalid={fieldErrors.model ? true : undefined}
              aria-describedby={fieldErrors.model ? "llm-model-error" : undefined}
            />
            {fieldErrors.model && (
              <span id="llm-model-error" className="mt-1 block text-bad">
                {fieldErrors.model}
              </span>
            )}
          </label>
          <label className="block text-xs">
            <span className="text-text-muted">API 密钥</span>
            <input
              className={inputClass}
              type="password"
              value={apiKey}
              onChange={(e) => setApiKey(e.target.value)}
              placeholder={hasKey ? "已保存（留空则不修改）" : "未设置"}
              spellCheck={false}
              autoComplete="off"
            />
          </label>
        </div>

        <p className="mt-3 text-xs text-text-muted">
          密钥只保存在本机的数据库里，界面和日志里都不会出现它。
        </p>

        <div className="mt-4 flex items-center gap-3">
          <button
            onClick={save}
            disabled={!loaded || saving}
            className="px-3 py-1.5 text-sm rounded-md bg-accent-soft text-accent hover:bg-accent hover:text-surface transition-colors disabled:opacity-50"
          >
            {saving ? "保存中…" : "保存"}
          </button>
          {savedNote && <span className="text-xs text-accent">{savedNote}</span>}
        </div>

        {error && (
          <p className="mt-3 text-xs text-bad whitespace-pre-wrap" role="alert">
            {error}
          </p>
        )}
      </Panel>
    </div>
  );
}

export default Settings;
