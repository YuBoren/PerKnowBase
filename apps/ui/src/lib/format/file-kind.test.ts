import { describe, expect, it } from "vitest";

import type { FileKind } from "../tauri-api";
import { isTextPreviewable } from "./file-kind";

const TEXT_KINDS: FileKind[] = ["text", "markdown", "html", "csv", "json", "notebook", "code"];
const BINARY_KINDS: FileKind[] = ["pdf", "docx", "xlsx", "image", "other"];

describe("isTextPreviewable", () => {
  it("returns true for text-like formats", () => {
    for (const kind of TEXT_KINDS) {
      expect(isTextPreviewable(kind)).toBe(true);
    }
  });

  it("returns false for binary formats", () => {
    for (const kind of BINARY_KINDS) {
      expect(isTextPreviewable(kind)).toBe(false);
    }
  });
});
