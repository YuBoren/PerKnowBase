import { useCallback, useState } from "react";

import { toAppError } from "../../lib/errors";
import { useAppStore } from "../../lib/store/app-store";
import { commands } from "../../lib/tauri-api";
import type { SourceLocation, TextPreview } from "../../lib/tauri-api";

export type TextPreviewState = {
  relPath: string;
  location: SourceLocation;
  preview: TextPreview;
} | null;

/**
 * 打开某个位置的文本预览（`fs_read_text` + 内置查看器状态）。
 * 供「极简命中」与「总结引用」共用，保证行/页/图片跳转行为一致（docs/project-structure.md §4.2 规则 5）。
 */
export function useTextPreview() {
  const [state, setState] = useState<TextPreviewState>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const open = useCallback(async (relPath: string, location: SourceLocation) => {
    const kbId = useAppStore.getState().kbId;
    if (!kbId) {
      setError("KB_NOT_FOUND");
      return;
    }
    setError(null);
    setLoading(true);
    try {
      const preview = await commands.fs_read_text({
        kb_id: kbId,
        rel_path: relPath,
        max_bytes: 512 * 1024,
      });
      setState({ relPath, location, preview });
    } catch (failure) {
      setError(toAppError(failure).code);
    } finally {
      setLoading(false);
    }
  }, []);

  const close = useCallback(() => setState(null), []);

  return { state, loading, error, open, close };
}
