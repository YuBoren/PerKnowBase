import { useEffect, useRef, useState } from "react";

import { PageHeader } from "../../components/PageHeader";
import { LLM_PROVIDER_OPTIONS } from "../../features/settings/llm-provider";
import { useAppSettings } from "../../features/settings/use-app-settings";
import { useLlmSettings } from "../../features/settings/use-llm-settings";
import { useSettingsTransfer } from "../../features/settings/use-settings-transfer";
import { errorText } from "../../lib/errors";
import { toTheme, useAppStore } from "../../lib/store/app-store";
import type { LlmProvider } from "../../lib/tauri-api";
import { t } from "../../locales/zh-CN";

type LlmForm = {
  enabled: boolean;
  provider: LlmProvider;
  baseUrl: string;
  model: string;
  timeoutMs: string;
  maxTokens: string;
  secret: string;
};

const EMPTY_FORM: LlmForm = {
  enabled: false,
  provider: "openai_compat",
  baseUrl: "",
  model: "",
  timeoutMs: "60000",
  maxTokens: "",
  secret: "",
};

type GeneralForm = {
  theme: string;
  locale: string;
};

type AdvancedForm = {
  previewChars: string;
  topK: string;
  rrfK: string;
  intervalSecs: string;
  activeSync: boolean;
};

const EMPTY_GENERAL: GeneralForm = { theme: "system", locale: "zh-CN" };
const EMPTY_ADVANCED: AdvancedForm = {
  previewChars: "240",
  topK: "10",
  rrfK: "60",
  intervalSecs: "60",
  activeSync: true,
};

/** 校验高级组数字字段；返回错误文案或 null。 */
function validateAdvanced(form: AdvancedForm): string | null {
  const fields: Array<[string, number, number, number]> = [
    ["预览字符上限", Number(form.previewChars), 80, 2000],
    ["默认返回条数", Number(form.topK), 1, 50],
    ["RRF 常数", Number(form.rrfK), 10, 200],
    ["监听周期", Number(form.intervalSecs), 10, 3600],
  ];
  for (const [label, value, min, max] of fields) {
    if (!Number.isInteger(value) || value < min || value > max) {
      return `${label}需为 ${min}..=${max} 的整数。`;
    }
  }
  return null;
}

/**
 * 设置页（owner：A 主持；LLM 配置/密钥面板为 W3-D3，owner：D）。
 *
 * 目前只落地 LLM 分组：配置校验、密钥只写不回显、探活入口。通用/高级/导入导出分组由 A 在后续周补齐。
 */
export function SettingsPage() {
  const { settings, loading, saving, probing, error, notice, probeResult, load, save, setSecret, probe } =
    useLlmSettings();
  const transfer = useSettingsTransfer(load);
  const appSettings = useAppSettings();
  const setTheme = useAppStore((state) => state.setTheme);
  const setLocale = useAppStore((state) => state.setLocale);
  const [form, setForm] = useState<LlmForm>(EMPTY_FORM);
  const [validation, setValidation] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const [imported, setImported] = useState(false);
  const [generalForm, setGeneralForm] = useState<GeneralForm>(EMPTY_GENERAL);
  const [advancedForm, setAdvancedForm] = useState<AdvancedForm>(EMPTY_ADVANCED);
  const [advancedError, setAdvancedError] = useState<string | null>(null);
  const initializedRef = useRef(false);
  const generalInitializedRef = useRef(false);

  // 首次加载后把 `settings.llm` 初始化到表单（密钥字段始终清空，不回显）。
  // 只初始化一次：后续「保存密钥」会重新拉取 settings，若每次都重置表单会覆盖用户未保存的编辑。
  useEffect(() => {
    if (!settings || initializedRef.current) {
      return;
    }
    initializedRef.current = true;
    const llm = settings.llm;
    setForm({
      enabled: llm.enabled,
      provider: llm.provider,
      baseUrl: llm.base_url,
      model: llm.model,
      timeoutMs: String(llm.timeout_ms),
      maxTokens: llm.max_tokens == null ? "" : String(llm.max_tokens),
      secret: "",
    });
  }, [settings]);

  // 首次加载后把通用/高级设置初始化到表单；只初始化一次，避免覆盖未保存的编辑。
  useEffect(() => {
    const s = appSettings.settings;
    if (!s || generalInitializedRef.current) {
      return;
    }
    generalInitializedRef.current = true;
    setGeneralForm({ theme: s.ui.theme, locale: s.ui.locale });
    setAdvancedForm({
      previewChars: String(s.display.preview_chars),
      topK: String(s.search.top_k),
      rrfK: String(s.search.rrf_k),
      intervalSecs: String(s.watch.interval_secs),
      activeSync: s.watch.active_sync,
    });
  }, [appSettings.settings]);

  function set<K extends keyof LlmForm>(key: K, value: LlmForm[K]) {
    setForm((current) => ({ ...current, [key]: value }));
  }

  function validate(): boolean {
    const timeout = Number(form.timeoutMs);
    if (!Number.isInteger(timeout) || timeout <= 0) {
      setValidation("超时需为正整数（毫秒）。");
      return false;
    }
    const maxTokens = form.maxTokens.trim() === "" ? null : Number(form.maxTokens);
    if (maxTokens !== null && (!Number.isInteger(maxTokens) || maxTokens <= 0)) {
      setValidation("输出上限需为正整数。");
      return false;
    }
    if (form.enabled) {
      if (!form.baseUrl.trim()) {
        setValidation("接口地址不能为空。");
        return false;
      }
      if (!form.model.trim()) {
        setValidation("模型名不能为空。");
        return false;
      }
    }
    setValidation(null);
    return true;
  }

  async function handleSave() {
    if (!validate()) {
      return;
    }
    const maxTokens = form.maxTokens.trim() === "" ? null : Number(form.maxTokens);
    await save({
      provider: form.provider,
      baseUrl: form.baseUrl,
      model: form.model,
      timeoutMs: Number(form.timeoutMs),
      maxTokens,
      enabled: form.enabled,
    });
  }

  async function handleSaveSecret() {
    if (!form.secret) {
      return;
    }
    await setSecret(form.provider, form.secret);
    setForm((current) => ({ ...current, secret: "" }));
  }

  async function handleClearSecret() {
    await setSecret(form.provider, "");
  }

  async function handleCopy() {
    if (await transfer.copy()) {
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1500);
    }
  }

  async function handleImport() {
    if (await transfer.importSettings()) {
      setImported(true);
    }
  }

  async function handleSaveGeneral() {
    const ok = await appSettings.saveGeneral(generalForm);
    if (ok) {
      setTheme(toTheme(generalForm.theme));
      setLocale(generalForm.locale);
    }
  }

  async function handleSaveAdvanced() {
    const message = validateAdvanced(advancedForm);
    if (message) {
      setAdvancedError(message);
      return;
    }
    setAdvancedError(null);
    await appSettings.saveAdvanced({
      previewChars: Number(advancedForm.previewChars),
      topK: Number(advancedForm.topK),
      rrfK: Number(advancedForm.rrfK),
      intervalSecs: Number(advancedForm.intervalSecs),
      activeSync: advancedForm.activeSync,
    });
  }

  const hasKey = settings?.llm.has_key ?? false;
  const canProbe = settings != null && settings.llm.enabled && hasKey && !probing;

  return (
    <section className="page">
      <PageHeader title={t("settings.title")} />

      <div className="settings-group">
        <h2 className="settings-group__title">{t("settings.llm.title")}</h2>
        {loading ? (
          <p className="muted">{t("settings.loading")}</p>
        ) : (
          <>
            {error ? (
              <p className="kb-alert" role="alert">
                {errorText(error)} [{error.code}]
                {error.code === "INTERNAL" && error.message ? `：${error.message}` : ""}
              </p>
            ) : null}
            {notice ? <p className="kb-notice">{notice}</p> : null}

            <label className="settings-row settings-row--check">
              <input
                type="checkbox"
                checked={form.enabled}
                onChange={(event) => set("enabled", event.target.checked)}
              />
              <span>{t("settings.llm.enabled")}</span>
            </label>

            <label className="settings-row">
              <span className="settings-row__label">{t("settings.llm.provider")}</span>
              <select
                className="settings-row__control"
                value={form.provider}
                onChange={(event) => set("provider", event.target.value as LlmProvider)}
              >
                {LLM_PROVIDER_OPTIONS.map((option) => (
                  <option key={option.value} value={option.value}>
                    {option.label}
                  </option>
                ))}
              </select>
            </label>

            <label className="settings-row">
              <span className="settings-row__label">{t("settings.llm.baseUrl")}</span>
              <input
                className="settings-row__control"
                value={form.baseUrl}
                onChange={(event) => set("baseUrl", event.target.value)}
                placeholder="https://api.example.com/v1"
              />
            </label>

            <label className="settings-row">
              <span className="settings-row__label">{t("settings.llm.model")}</span>
              <input
                className="settings-row__control"
                value={form.model}
                onChange={(event) => set("model", event.target.value)}
                placeholder="deepseek-chat"
              />
            </label>

            <label className="settings-row">
              <span className="settings-row__label">{t("settings.llm.timeoutMs")}</span>
              <input
                className="settings-row__control"
                value={form.timeoutMs}
                onChange={(event) => set("timeoutMs", event.target.value)}
                inputMode="numeric"
              />
            </label>

            <label className="settings-row">
              <span className="settings-row__label">{t("settings.llm.maxTokens")}</span>
              <input
                className="settings-row__control"
                value={form.maxTokens}
                onChange={(event) => set("maxTokens", event.target.value)}
                placeholder={t("settings.llm.maxTokensPlaceholder")}
                inputMode="numeric"
              />
            </label>

            <div className="settings-row">
              <span className="settings-row__label">{t("settings.llm.secret")}</span>
              <input
                className="settings-row__control"
                type="password"
                value={form.secret}
                onChange={(event) => set("secret", event.target.value)}
                placeholder={hasKey ? t("settings.llm.secretStored") : t("settings.llm.secretEmpty")}
                autoComplete="off"
              />
              <button type="button" className="kb-action" disabled={!form.secret || saving} onClick={() => void handleSaveSecret()}>
                {t("settings.llm.saveSecret")}
              </button>
              <button type="button" className="kb-action kb-action--danger" disabled={!hasKey || saving} onClick={() => void handleClearSecret()}>
                {t("settings.llm.clearSecret")}
              </button>
            </div>

            {validation ? <p className="kb-alert">{validation}</p> : null}

            <div className="settings-actions">
              <button type="button" className="kb-form__submit" disabled={saving} onClick={() => void handleSave()}>
                {t("settings.llm.save")}
              </button>
              <button type="button" className="kb-action" disabled={!canProbe} onClick={() => void probe()}>
                {probing ? t("settings.llm.probing") : t("settings.llm.probe")}
              </button>
            </div>

            {!canProbe && !probing ? <p className="muted">{t("settings.llm.probeHint")}</p> : null}
            {probeResult ? (
              probeResult.ok ? (
                <p className="kb-notice">
                  {t("settings.llm.probeOk")}
                  {probeResult.model ? `（${probeResult.model}）` : ""} · {Number(probeResult.latency_ms)}ms
                </p>
              ) : (
                <p className="kb-alert">
                  {t("settings.llm.probeFailed")}
                  {probeResult.error ? `：${errorText(probeResult.error)} [${probeResult.error.code}]` : ""}
                </p>
              )
            ) : null}
          </>
        )}
      </div>

      <div className="settings-group">
        <h2 className="settings-group__title">{t("settings.transfer.title")}</h2>
        <p className="muted">{t("settings.transfer.hint")}</p>

        <div className="settings-transfer">
          <div className="settings-row">
            <span className="settings-row__label">{t("settings.transfer.export")}</span>
            <button
              type="button"
              className="kb-action"
              disabled={transfer.busy}
              onClick={() => void transfer.exportSettings()}
            >
              {t("settings.transfer.exportAction")}
            </button>
          </div>

          {transfer.exported !== null ? (
            <div className="settings-transfer__export">
              <textarea className="settings-transfer__textarea" readOnly value={transfer.exported} rows={6} />
              <button
                type="button"
                className="kb-action"
                disabled={transfer.busy}
                onClick={() => void handleCopy()}
              >
                {copied ? t("search.copied") : t("settings.transfer.copy")}
              </button>
            </div>
          ) : null}

          <label className="settings-row">
            <span className="settings-row__label">{t("settings.transfer.import")}</span>
            <textarea
              className="settings-transfer__textarea"
              value={transfer.importText}
              onChange={(event) => transfer.setImportText(event.target.value)}
              placeholder={t("settings.transfer.importPlaceholder")}
              rows={6}
            />
          </label>

          <div className="settings-actions">
            <button
              type="button"
              className="kb-form__submit"
              disabled={transfer.busy || !transfer.importText.trim()}
              onClick={() => void handleImport()}
            >
              {t("settings.transfer.importAction")}
            </button>
          </div>

          {transfer.error ? (
            <p className="kb-alert" role="alert">
              {errorText(transfer.error)} [{transfer.error.code}]
            </p>
          ) : null}
          {imported ? <p className="kb-notice">{t("settings.transfer.imported")}</p> : null}
        </div>
      </div>

      <div className="settings-group">
        <h2 className="settings-group__title">{t("settings.general.title")}</h2>
        <label className="settings-row">
          <span className="settings-row__label">{t("settings.general.theme")}</span>
          <select
            className="settings-row__control"
            value={generalForm.theme}
            onChange={(event) => setGeneralForm((current) => ({ ...current, theme: event.target.value }))}
          >
            <option value="system">{t("settings.general.themeSystem")}</option>
            <option value="light">{t("settings.general.themeLight")}</option>
            <option value="dark">{t("settings.general.themeDark")}</option>
          </select>
        </label>
        <label className="settings-row">
          <span className="settings-row__label">{t("settings.general.locale")}</span>
          <select
            className="settings-row__control"
            value={generalForm.locale}
            onChange={(event) => setGeneralForm((current) => ({ ...current, locale: event.target.value }))}
          >
            <option value="zh-CN">{t("settings.general.localeZh")}</option>
          </select>
        </label>
        <div className="settings-actions">
          <button
            type="button"
            className="kb-form__submit"
            disabled={appSettings.saving}
            onClick={() => void handleSaveGeneral()}
          >
            {t("settings.general.save")}
          </button>
        </div>
      </div>

      <div className="settings-group">
        <h2 className="settings-group__title">{t("settings.advanced.title")}</h2>
        <label className="settings-row">
          <span className="settings-row__label">{t("settings.advanced.previewChars")}</span>
          <input
            className="settings-row__control"
            value={advancedForm.previewChars}
            onChange={(event) => setAdvancedForm((current) => ({ ...current, previewChars: event.target.value }))}
            inputMode="numeric"
          />
        </label>
        <label className="settings-row">
          <span className="settings-row__label">{t("settings.advanced.topK")}</span>
          <input
            className="settings-row__control"
            value={advancedForm.topK}
            onChange={(event) => setAdvancedForm((current) => ({ ...current, topK: event.target.value }))}
            inputMode="numeric"
          />
        </label>
        <label className="settings-row">
          <span className="settings-row__label">{t("settings.advanced.rrfK")}</span>
          <input
            className="settings-row__control"
            value={advancedForm.rrfK}
            onChange={(event) => setAdvancedForm((current) => ({ ...current, rrfK: event.target.value }))}
            inputMode="numeric"
          />
        </label>
        <label className="settings-row">
          <span className="settings-row__label">{t("settings.advanced.intervalSecs")}</span>
          <input
            className="settings-row__control"
            value={advancedForm.intervalSecs}
            onChange={(event) => setAdvancedForm((current) => ({ ...current, intervalSecs: event.target.value }))}
            inputMode="numeric"
          />
        </label>
        <label className="settings-row settings-row--check">
          <input
            type="checkbox"
            checked={advancedForm.activeSync}
            onChange={(event) => setAdvancedForm((current) => ({ ...current, activeSync: event.target.checked }))}
          />
          <span>{t("settings.advanced.activeSync")}</span>
        </label>
        {advancedError ? <p className="kb-alert">{advancedError}</p> : null}
        <div className="settings-actions">
          <button
            type="button"
            className="kb-form__submit"
            disabled={appSettings.saving}
            onClick={() => void handleSaveAdvanced()}
          >
            {t("settings.advanced.save")}
          </button>
        </div>
        {appSettings.error ? (
          <p className="kb-alert" role="alert">
            {errorText(appSettings.error)} [{appSettings.error.code}]
          </p>
        ) : null}
        {appSettings.notice ? <p className="kb-notice">{appSettings.notice}</p> : null}
      </div>
    </section>
  );
}
