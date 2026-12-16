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
  "search.openFailed": "无法打开该位置。",
  "search.openFailedPathChanged": "原文件已变更或删除，无法跳转。",
  "history.title": "检索历史",
  "kbManage.title": "知识库管理",
  "browser.title": "知识依据浏览",
  "settings.title": "设置",
  // 错误码文案：键 = `AppError.user_message_key`（contracts/interface-contracts.md §2）。
  "error.kb.not_found": "知识库不存在或已被移动。",
  "error.kb.already_open": "该知识库已经打开。",
  "error.kb.busy": "知识库正忙，请稍后重试。",
  "error.kb.corrupted": "知识库文件已损坏，无法读取。",
  "error.kb.schema_too_new": "知识库版本高于当前应用，请升级应用。",
  "error.fs.path_not_found": "路径不存在。",
  "error.fs.path_outside": "路径越出了知识库目录。",
  "error.fs.conflict": "目标已存在，未覆盖任何文件。",
  "error.fs.locked": "文件被其他进程占用，请稍后重试。",
  "error.parse.failed": "文件解析失败。",
  "error.parse.unsupported": "暂不支持该文件格式。",
  "error.parse.unavailable": "解析服务不可用，请重试。",
  "error.embed.failed": "向量化失败，请重试。",
  "error.embed.model_missing": "嵌入模型未就绪，请先在设置中下载。",
  "error.index.unavailable": "索引服务不可用，请重试。",
  "error.index.rebuild_required": "索引与元数据不一致，需要重建。",
  "error.search.invalid": "检索参数不正确。",
  "error.search.cancelled": "检索已取消。",
  "error.llm.not_configured": "尚未配置 LLM。",
  "error.llm.auth": "LLM 鉴权失败，请检查密钥。",
  "error.llm.rate_limited": "LLM 触发限流，请稍后重试。",
  "error.llm.timeout": "LLM 请求超时，请重试。",
  "error.llm.invalid": "LLM 返回内容无法解析。",
  "error.settings.invalid": "设置内容不合法。",
  "error.export.invalid": "导出包不完整或校验失败。",
  "error.export.version": "导出包版本不受支持。",
  "error.sync.in_progress": "同步任务进行中，请稍后重试。",
  "error.cancelled": "操作已取消。",
  "error.io": "文件读写失败，请重试。",
  "error.internal": "内部错误，请把错误码反馈给开发者。",
  "common.retry": "重试",

} as const;

export type MessageKey = keyof typeof DICT;

/** 取界面文案；缺键时直接抛出（构建期由 TS 的 key 联合类型挡住）。 */
export function t(key: MessageKey): string {
  return DICT[key];
}
