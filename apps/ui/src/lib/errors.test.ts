import { describe, expect, it } from "vitest";

import { isAppError, toAppError } from "./errors";
import type { AppError } from "./tauri-api";

const appError: AppError = {
  code: "KB_NOT_FOUND",
  message: "知识库不存在或已被移动",
  details: { kb_id: "kb-1" },
  retryable: false,
  correlation_id: "0199a1f0-5f1a-7c3a-9d2e-8b1f2a3c4d5e",
  user_message_key: "error.kb.not_found",
};

describe("toAppError", () => {
  it("passes through a contract-shaped error", () => {
    expect(toAppError(appError)).toBe(appError);
  });

  it("wraps a plain string as INTERNAL", () => {
    const error = toAppError("command search_minimal not found");
    expect(error.code).toBe("INTERNAL");
    expect(error.message).toBe("command search_minimal not found");
    expect(error.retryable).toBe(false);
    expect(error.user_message_key).toBe("error.internal");
  });

  it("wraps an Error instance as INTERNAL", () => {
    const error = toAppError(new Error("boom"));
    expect(error.code).toBe("INTERNAL");
    expect(error.message).toBe("boom");
  });
});

describe("isAppError", () => {
  it("recognizes contract-shaped errors", () => {
    expect(isAppError(appError)).toBe(true);
  });

  it("rejects arbitrary values", () => {
    expect(isAppError({ code: "X" })).toBe(false);
    expect(isAppError(null)).toBe(false);
    expect(isAppError("nope")).toBe(false);
  });
});
