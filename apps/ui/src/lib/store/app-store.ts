import { create } from "zustand";

export type Theme = "light" | "dark" | "system";

type AppState = {
  theme: Theme;
  locale: string;
  /** 当前打开的知识库；Phase-1 由 `kb_open` 的结果写入。 */
  kbId: string | null;
  setTheme: (theme: Theme) => void;
  setLocale: (locale: string) => void;
  setKbId: (kbId: string | null) => void;
};

/** 应用级只读配置 + 当前 KB。跨 tab 只能共享这类只读配置（BAN-21）。 */
export const useAppStore = create<AppState>((set) => ({
  theme: "system",
  locale: "zh-CN",
  kbId: null,
  setTheme: (theme) => set({ theme }),
  setLocale: (locale) => set({ locale }),
  setKbId: (kbId) => set({ kbId }),
}));
