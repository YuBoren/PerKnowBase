import { t } from "../locales/zh-CN";
import type { MessageKey } from "../locales/zh-CN";
import type { AppError } from "./tauri-api";

/** 判断一个未知值是否已经是契约错误载荷（`AppError`）。 */
export function isAppError(value: unknown): value is AppError {
  if (typeof value !== "object" || value === null) {
    return false;
  }
  const candidate = value as Record<string, unknown>;
  return (
    typeof candidate.code === "string" &&
    typeof candidate.message === "string" &&
    typeof candidate.retryable === "boolean" &&
    typeof candidate.user_message_key === "string"
  );
}

/**
 * 把 Tauri `invoke` 的拒绝值规整为 `AppError`：已经是契约错误的原样返回，
 * 其余（字符串、异常对象等）包装成 `INTERNAL`，保证页面拿到统一的错误结构。
 */
/**
 * 取本地化文案：按 `user_message_key` 查字典；后端新增了未知键时退回 `message`，
 * 保证界面不会因为多一个错误码而空白（A3：错误码 → 文案全链路）。
 */
export function errorText(error: AppError): string {
  try {
    return t(error.user_message_key as MessageKey);
  } catch {
    return error.message;
  }
}

export function toAppError(error: unknown): AppError {
  if (isAppError(error)) {
    return error;
  }
  const message = error instanceof Error ? error.message : String(error);
  return {
    code: "INTERNAL",
    message,
    details: null,
    retryable: false,
    correlation_id: "",
    user_message_key: "error.internal",
  };
}
