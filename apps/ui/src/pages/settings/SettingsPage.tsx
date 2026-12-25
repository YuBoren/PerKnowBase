import { useEffect, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";

import { PageHeader } from "../../components/PageHeader";
import { LLM_PROVIDER_OPTIONS } from "../../features/settings/llm-provider";
import { useAppSettings } from "../../features/settings/use-app-settings";
import { useLlmSettings } from "../../features/settings/use-llm-settings";
import { useSettingsTransfer } from "../../features/settings/use-settings-transfer";
import { errorText } from "../../lib/errors";
import { toTheme, useAppStore } from "../../lib/store/app-store";
import type { AppSettings, LlmProvider } from "../../lib/tauri-api";
import { t } from "../../locales/zh-CN";
import { KbAdvancedSettings } from "./KbAdvancedSettings";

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
  topKOptions: string;
  rrfK: string;
  intervalSecs: string;
  activeSync: boolean;
  hybridKind: "hybrid" | "bm25_only" | "vector_only";
  bm25Weight: string;
  vectorWeight: string;
  storageRoot: string;
  historyMaxItems: string;
  historyMaxMb: string;
};

const EMPTY_GENERAL: GeneralForm = { theme: "system", locale: "zh-CN" };
const EMPTY_ADVANCED: AdvancedForm = {
  previewChars: "240",
  topK: "10",
  topKOptions: "5, 10, 20",
  rrfK: "60",
  intervalSecs: "60",
  activeSync: true,
  hybridKind: "hybrid",
  bm25Weight: "0.5",
  vectorWeight: "0.5",
  storageRoot: "",
  historyMaxItems: "500",
  historyMaxMb: "50",
};

/** 解析 `display.top_k_options` 的逗号/空格分隔整数列表。 */
function parseTopKOptions(text: string): number[] | null {
  const parts = text.split(/[,，\s]+/).filter(Boolean);
  if (parts.length === 0) {
    return null;
  }
  const values = parts.map(Number);
  if (values.some((value) => !Number.isInteger(value) || value < 1 || value > 50)) {
    return null;
  }
  return [...new Set(values)];
}

/** 校验高级组字段；返回错误文案或 null。 */
function validateAdvanced(form: AdvancedForm): string | null {
  const fields: Array<[string, number, number, number]> = [
    ["预览字符上限", Number(form.previewChars), 80, 2000],
    ["默认返回条数", Number(form.topK), 1, 50],
    ["RRF 常数", Number(form.rrfK), 10, 200],
    ["监听周期", Number(form.intervalSecs), 10, 3600],
    ["历史保留条数", Number(form.historyMaxItems), 1, 100000],
    ["历史上限（MB）", Number(form.historyMaxMb), 1, 102400],
  ];
  for (const [label, value, min, max] of fields) {
    if (!Number.isInteger(value) || value < min || value > max) {
      return `${label}需为 ${min}..=${max} 的整数。`;
    }
  }
  if (parseTopKOptions(form.topKOptions) === null) {
    return "可选返回条数档位需为 1..=50 的整数，用逗号分隔（如 5, 10, 20）。";
  }
  if (!form.storageRoot.trim()) {
    return "数据存储地址不能为空。";
  }
  if (form.hybridKind === "hybrid") {
    const bm25 = Number(form.bm25Weight);
    const vector = Number(form.vectorWeight);
    if (!Number.isFinite(bm25) || !Number.isFinite(vector) || bm25 < 0 || vector < 0 || bm25 > 1 || vector > 1) {
      return "混合检索权重需在 0..=1 之间。";
    }
    if (Math.abs(bm25 + vector - 1) > 0.001) {
      return "混合检索权重之和必须为 1（例如 BM25 0.5 / 向量 0.5）。";
    }
  }
  return null;
}

function llmFormFrom(settings: AppSettings): LlmForm {
  const llm = settings.llm;
  return {
    enabled: llm.enabled,
    provider: llm.provider,
    baseUrl: llm.base_url,
    model: llm.model,
    timeoutMs: String(llm.timeout_ms),
    maxTokens: llm.max_tokens == null ? "" : String(llm.max_tokens),
    secret: "",
  };
}

function advancedFromSettings(settings: AppSettings): AdvancedForm {
  const hybrid = settings.search.default_hybrid;
  const weights = hybrid.kind === "hybrid" ? hybrid.weights : { bm25: 0.5, vector: 0.5 };
  const rrfK = hybrid.kind === "hybrid" ? hybrid.rrf_k : settings.search.rrf_k;
  return {
    previewChars: String(settings.display.preview_chars),
    topK: String(settings.search.top_k),
    topKOptions: settings.display.top_k_options.join(", "),
    rrfK: String(rrfK),
    intervalSecs: String(settings.watch.interval_secs),
    activeSync: settings.watch.active_sync,
    hybridKind: hybrid.kind,
    bm25Weight: String(weights.bm25),
    vectorWeight: String(weights.vector),
    storageRoot: settings.storage.storage_root,
    historyMaxItems: String(settings.storage.history_limit.max_items),
    historyMaxMb: String(Math.max(1, Math.round(settings.storage.history_limit.max_bytes / (1024 * 1024)))),
  };
}

/**
 * 设置页（owner：A 主持；LLM 配置/密钥面板为 W3-D3，owner：D）。
 *
 * LLM 配置/密钥面板由 D 负责；通用/高级（存储、历史、展示、检索、监听）与知识库高级配置由 A/D 在 W4/W5 接入。
 */
export function SettingsPage() {
  const { settings, loading, saving, probing, error, notice, probeResult, load, save, setSecret, probe } =
    useLlmSettings();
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
  const transfer = useSettingsTransfer(async (imported) => {
    initializedRef.current = false;
    generalInitializedRef.current = false;
    setForm(llmFormFrom(imported));
    setGeneralForm({ theme: imported.ui.theme, locale: imported.ui.locale });
    setAdvancedForm(advancedFromSettings(imported));
    await Promise.all([load(), appSettings.load()]);
  });

  // 首次加载后把 `settings.llm` 初始化到表单（密钥字段始终清空，不回显）。
  // 只初始化一次：后续「保存密钥」会重新拉取 settings，若每次都重置表单会覆盖用户未保存的编辑。
  useEffect(() => {
    if (!settings || initializedRef.current) {
      return;
    }
    initializedRef.current = true;
    setForm(llmFormFrom(settings));
  }, [settings]);

  // 首次加载后把通用/高级设置初始化到表单；只初始化一次，避免覆盖未保存的编辑。
  useEffect(() => {
    const s = appSettings.settings;
    if (!s || generalInitializedRef.current) {
      return;
    }
    generalInitializedRef.current = true;
    setGeneralForm({ theme: s.ui.theme, locale: s.ui.locale });
    setAdvancedForm(advancedFromSettings(s));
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
    const topKOptions = parseTopKOptions(advancedForm.topKOptions);
    if (!topKOptions) {
      return;
    }
    await appSettings.saveAdvanced({
      previewChars: Number(advancedForm.previewChars),
      topK: Number(advancedForm.topK),
      topKOptions,
      rrfK: Number(advancedForm.rrfK),
      intervalSecs: Number(advancedForm.intervalSecs),
      activeSync: advancedForm.activeSync,
      hybridKind: advancedForm.hybridKind,
      bm25Weight: Number(advancedForm.bm25Weight),
      vectorWeight: Number(advancedForm.vectorWeight),
      storageRoot: advancedForm.storageRoot,
      historyMaxItems: Number(advancedForm.historyMaxItems),
      historyMaxBytes: Number(advancedForm.historyMaxMb) * 1024 * 1024,
    });
  }

  async function chooseStorageRoot() {
    try {
      const selected = await open({ directory: true, multiple: false, title: "选择数据存储地址" });
      if (typeof selected === "string" && selected) {
        setAdvancedForm((current) => ({ ...current, storageRoot: selected }));
      }
    } catch {
      // 用户取消/对话框不可用时保留当前输入。
    }
  }

  const RRF_HELP =
    "RRF 常数 k（Reciprocal Rank Fusion）：融合分 = Σ 权重 /（k + 该路名次），默认 60；k 越大，头部名次差异越小、排名越平滑。";
  const TOP_K_OPTIONS_HELP =
    "display.top_k_options：检索页“返回条数”下拉框的候选档位（JSON 数组，1..=50）；默认返回条数由 search.top_k 决定。";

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
          <span className="settings-row__label" title="知识库副本的存储根目录；修改仅对之后新建的知识库生效">数据存储地址（仅新库生效）</span>
          <input
            className="settings-row__control"
            value={advancedForm.storageRoot}
            onChange={(event) => setAdvancedForm((current) => ({ ...current, storageRoot: event.target.value }))}
          />
          <button type="button" className="kb-action" onClick={() => void chooseStorageRoot()}>
            选择目录
          </button>
        </label>
        <label className="settings-row">
          <span className="settings-row__label" title="每个知识库最多保留的检索历史条数">检索历史存储上限（条）</span>
          <input
            className="settings-row__control"
            value={advancedForm.historyMaxItems}
            onChange={(event) => setAdvancedForm((current) => ({ ...current, historyMaxItems: event.target.value }))}
            inputMode="numeric"
          />
        </label>
        <label className="settings-row">
          <span className="settings-row__label" title="每个知识库检索历史占用的最大字节数（JSON: storage.history_limit.max_bytes）">检索历史存储上限（MB）</span>
          <input
            className="settings-row__control"
            value={advancedForm.historyMaxMb}
            onChange={(event) => setAdvancedForm((current) => ({ ...current, historyMaxMb: event.target.value }))}
            inputMode="numeric"
          />
        </label>
        <label className="settings-row">
          <span className="settings-row__label" title="应用级默认检索通道；可在单次检索请求中被覆盖">默认检索通道</span>
          <select
            className="settings-row__control"
            value={advancedForm.hybridKind}
            onChange={(event) =>
              setAdvancedForm((current) => ({
                ...current,
                hybridKind: event.target.value as AdvancedForm["hybridKind"],
              }))
            }
          >
            <option value="hybrid">混合（BM25 + 向量 + RRF）</option>
            <option value="bm25_only">仅 BM25（关键词）</option>
            <option value="vector_only">仅向量（语义）</option>
          </select>
        </label>
        {advancedForm.hybridKind === "hybrid" ? (
          <>
            <label className="settings-row">
              <span className="settings-row__label" title="混合检索中 BM25 与向量分数的加权系数，两者之和必须为 1">BM25 权重</span>
              <input
                className="settings-row__control"
                value={advancedForm.bm25Weight}
                onChange={(event) => setAdvancedForm((current) => ({ ...current, bm25Weight: event.target.value }))}
                inputMode="decimal"
              />
            </label>
            <label className="settings-row">
              <span className="settings-row__label" title="混合检索中向量分数的加权系数，与 BM25 权重之和必须为 1">向量权重</span>
              <input
                className="settings-row__control"
                value={advancedForm.vectorWeight}
                onChange={(event) => setAdvancedForm((current) => ({ ...current, vectorWeight: event.target.value }))}
                inputMode="decimal"
              />
            </label>
          </>
        ) : null}
        <label className="settings-row">
          <span className="settings-row__label" title={RRF_HELP}>
            {t("settings.advanced.rrfK")} <span aria-hidden="true">ⓘ</span>
          </span>
          <input
            className="settings-row__control"
            value={advancedForm.rrfK}
            onChange={(event) => setAdvancedForm((current) => ({ ...current, rrfK: event.target.value }))}
            inputMode="numeric"
            title={RRF_HELP}
          />
        </label>
        <p className="muted" title={RRF_HELP}>{RRF_HELP}</p>
        <label className="settings-row">
          <span className="settings-row__label" title="检索结果 preview 的最大字符数（80..=2000）；修改后对之后发起的检索生效">预览字符上限</span>
          <input
            className="settings-row__control"
            value={advancedForm.previewChars}
            onChange={(event) => setAdvancedForm((current) => ({ ...current, previewChars: event.target.value }))}
            inputMode="numeric"
          />
        </label>
        <label className="settings-row">
          <span className="settings-row__label" title="每次检索默认返回的命中条数（1..=50）；修改后对之后发起的检索生效">默认返回条数</span>
          <input
            className="settings-row__control"
            value={advancedForm.topK}
            onChange={(event) => setAdvancedForm((current) => ({ ...current, topK: event.target.value }))}
            inputMode="numeric"
          />
        </label>
        <label className="settings-row">
          <span className="settings-row__label" title={TOP_K_OPTIONS_HELP}>
            可选返回条数档位 <span aria-hidden="true">ⓘ</span>
          </span>
          <input
            className="settings-row__control"
            value={advancedForm.topKOptions}
            onChange={(event) => setAdvancedForm((current) => ({ ...current, topKOptions: event.target.value }))}
            placeholder="5, 10, 20"
            title={TOP_K_OPTIONS_HELP}
          />
        </label>
        <p className="muted" title={TOP_K_OPTIONS_HELP}>{TOP_K_OPTIONS_HELP}</p>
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
            title="仅控制应用内写操作（导入/移动/删除等 fs_*）后是否立即主动触发同步；外部文件资源管理器的变化始终由文件监听与周期兜底同步"
          />
          <span title="仅控制应用内写操作（导入/移动/删除等 fs_*）后是否立即主动触发同步；外部文件资源管理器的变化始终由文件监听与周期兜底同步">
            {t("settings.advanced.activeSync")}（外部文件监听始终生效）
          </span>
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

      <KbAdvancedSettings />
    </section>
  );
}
