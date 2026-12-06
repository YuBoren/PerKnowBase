//! 行 ↔ 契约类型的小工具：枚举按线上字符串存、JSON 列统一 `serde_json`、时间统一 epoch 毫秒。
//!
//! 目的只有一个：**转换失败必须变成 `KB_CORRUPTED`**，不允许 `unwrap` 或静默丢字段。

use perknow_contracts::{AppResult, Timestamp};
use perknow_core::{from_rfc3339_ms, to_rfc3339_ms};
use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::error;

/// 枚举 → 线上字符串（小写蛇形 / 大写码，由枚举自身的 serde 规则决定）；用于写入 TEXT 列。
pub(crate) fn enum_to_string<T: Serialize>(value: &T) -> AppResult<String> {
    match serde_json::to_value(value).map_err(|_| error::corrupted("cannot encode enum"))? {
        serde_json::Value::String(text) => Ok(text),
        _ => Err(error::corrupted("enum is not encoded as a string")),
    }
}

/// 线上字符串 → 枚举；未知取值视为 `KB_CORRUPTED`（不接受静默降级）。
pub(crate) fn enum_from_string<T: DeserializeOwned>(value: &str) -> AppResult<T> {
    serde_json::from_value(serde_json::Value::String(value.to_owned()))
        .map_err(|_| error::corrupted("unknown enum value in database"))
}

/// 契约结构 → JSON 文本（TEXT 列）。
pub(crate) fn to_json<T: Serialize>(value: &T) -> AppResult<String> {
    serde_json::to_string(value).map_err(|_| error::corrupted("cannot encode json column"))
}

/// JSON 文本 → 契约结构。
pub(crate) fn from_json<T: DeserializeOwned>(value: &str) -> AppResult<T> {
    serde_json::from_str(value).map_err(|_| error::corrupted("invalid json column"))
}

/// epoch 毫秒 → RFC 3339 UTC 毫秒（线上时间形态）。
pub(crate) fn ts(ms: i64) -> Timestamp {
    to_rfc3339_ms(ms)
}

/// RFC 3339 UTC 毫秒 → epoch 毫秒。
pub(crate) fn ts_ms(value: &str) -> AppResult<i64> {
    from_rfc3339_ms(value).ok_or_else(|| error::corrupted("invalid RFC 3339 timestamp"))
}
