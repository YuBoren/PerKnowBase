/**
 * 界面文案（zh-CN 默认语言；en-US 见 Phase-2）。
 *
 * 只放界面标签。错误提示文案按 `AppError.user_message_key`（如 `error.kb.busy`）取，
 * 键与 `contracts/interface-contracts.md` §2 一致，值随本字典补齐。
 */
const DICT = {
  "nav.kbManage": "知识库",
  "nav.browser": "浏览",
  "nav.search": "检索",
  "nav.history": "历史",
  "nav.settings": "设置",
  "status.index": "索引",
  "status.syncing": "同步中",
  "status.idle": "空闲",
  "common.placeholder": "Phase-0 骨架：页面结构已就位，业务在 Phase-1 接入。",
  "search.title": "检索工作区",
  "search.tabs": "标签",
  "search.empty": "尚未打开标签。",
  "search.newTab": "新建标签",
  "search.closeTab": "关闭标签",
  "search.placeholder": "输入查询，回车检索",
  "search.run": "检索",
  "search.searching": "检索中…",
  "search.noHits": "无匹配结果",
  "search.noKb": "请先在“知识库”页打开一个知识库。",
  "search.openFailed": "无法打开该位置（文件可能已变更）。",
  "history.title": "检索历史",
  "kbManage.title": "知识库管理",
  "browser.title": "知识依据浏览",
  "settings.title": "设置",
} as const;

export type MessageKey = keyof typeof DICT;

/** 取界面文案；缺键时直接抛出（构建期由 TS 的 key 联合类型挡住）。 */
export function t(key: MessageKey): string {
  return DICT[key];
}
