import { useState } from "react";

import type { PromptPackage } from "../lib/tauri-api";
import { t } from "../locales/zh-CN";

/** 测试模式结果：展示完整增强提示词，可一键复制到任意大模型。 */
export function PromptPackageView({ prompt }: { prompt: PromptPackage }) {
  const [copied, setCopied] = useState(false);

  async function copy() {
    try {
      await navigator.clipboard.writeText(prompt.rendered_prompt);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 2000);
    } catch {
      setCopied(false);
    }
  }

  return (
    <div className="prompt-package">
      <div className="prompt-package__bar">
        <span className="muted">
          {prompt.context_blocks.length} {t("search.promptBlocks")} · {prompt.token_estimate} {t("search.promptTokens")}
        </span>
        {prompt.truncated ? <span className="kb-notice">{t("search.promptTruncated")}</span> : null}
        <button type="button" className="kb-action" onClick={() => void copy()}>
          {copied ? t("search.copied") : t("search.copyPrompt")}
        </button>
      </div>
      <pre className="prompt-package__text">{prompt.rendered_prompt}</pre>
    </div>
  );
}
