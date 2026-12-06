//! 时间：DB 存 epoch 毫秒，JSON 用 RFC 3339 UTC 毫秒（`contracts/README.md` §4）。
//!
//! 不引入 chrono/time：只需要一个方向的格式化，用公历换算即可，减少依赖与体积（NFR-09）。

use perknow_contracts::Timestamp;

/// 当前 epoch 毫秒。
pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// 当前时间的 RFC 3339 UTC 毫秒字符串，例 `2026-10-31T09:09:05.123Z`。
pub fn now_rfc3339_ms() -> Timestamp {
    to_rfc3339_ms(now_ms())
}

/// epoch 毫秒 → RFC 3339 UTC 毫秒字符串。
pub fn to_rfc3339_ms(epoch_ms: i64) -> Timestamp {
    let secs = epoch_ms.div_euclid(1000);
    let millis = epoch_ms.rem_euclid(1000);
    let days = secs.div_euclid(86_400);
    let tod = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = tod / 3600;
    let minute = (tod % 3600) / 60;
    let second = tod % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z")
}

/// 公历换算（Howard Hinnant 的 `civil_from_days`，全整数、无分支依赖）。
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year, m, d)
}

/// RFC 3339 UTC 毫秒字符串 → epoch 毫秒。
///
/// 只接受本系统写出的形态：`YYYY-MM-DDTHH:MM:SS.mmmZ`（毫秒 1–3 位）或不带小数秒的
/// `YYYY-MM-DDTHH:MM:SSZ`；其他形态返回 `None`（调用方按“数据损坏”处理）。
pub fn from_rfc3339_ms(text: &str) -> Option<i64> {
    let (date, rest) = text.split_once('T')?;
    let body = rest.strip_suffix('Z')?;
    let (time, fraction) = match body.split_once('.') {
        Some((time, fraction)) => (time, Some(fraction)),
        None => (body, None),
    };

    let mut date_parts = date.split('-');
    let year: i64 = date_parts.next()?.parse().ok()?;
    let month: i64 = date_parts.next()?.parse().ok()?;
    let day: i64 = date_parts.next()?.parse().ok()?;
    if date_parts.next().is_some() {
        return None;
    }

    let mut time_parts = time.split(':');
    let hour: i64 = time_parts.next()?.parse().ok()?;
    let minute: i64 = time_parts.next()?.parse().ok()?;
    let second: i64 = time_parts.next()?.parse().ok()?;
    if time_parts.next().is_some() {
        return None;
    }

    let millis: i64 = match fraction {
        None => 0,
        Some(fraction) => {
            let digits: String = fraction.chars().take(3).collect();
            if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            let mut value: i64 = digits.parse().ok()?;
            for _ in digits.len()..3 {
                value *= 10;
            }
            value
        }
    };

    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return None;
    }

    let days = days_from_civil(year, month, day);
    Some((days * 86_400 + hour * 3600 + minute * 60 + second) * 1000 + millis)
}

/// 公历换算（`civil_from_days` 的逆运算，全整数）。
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let year_of_era = y - era * 400;
    let month_prime = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * month_prime + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_epoch_millis() {
        for millis in [0_i64, 1, 999, 1_700_000_000_123, -86_400_000] {
            let text = to_rfc3339_ms(millis);
            assert_eq!(from_rfc3339_ms(&text), Some(millis), "text = {text}");
        }
    }

    #[test]
    fn rejects_malformed() {
        assert_eq!(from_rfc3339_ms("2026-12-06 09:56:27Z"), None);
        assert_eq!(from_rfc3339_ms("2026-12-06T09:56:27+08:00"), None);
        assert_eq!(from_rfc3339_ms("2026-13-06T09:56:27.000Z"), None);
        assert_eq!(from_rfc3339_ms(""), None);
    }
}
