//! 中标金额解析与格式化。

use std::sync::LazyLock;

use regex::Regex;

static RE_MARKER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("采购结果|成交结果").expect("valid regex"));
static RE_NEXT_SECTION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[（(]?[四五六七八九十]+、[)）]?").expect("valid regex"));
static RE_PACKAGE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"采购包\s*\d+\s*[:：]").expect("valid regex"));
static RE_AMOUNT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"([\d,]{1,12}(?:\.\d{1,2})?)\s*(万)?元").expect("valid regex"));

/// 从公告 description 解析中标金额合计（单位：元）；非结果公告或无金额返回 `None`。
pub fn parse_winning_amount(desc: &str) -> Option<f64> {
    let desc = desc.replace('\u{a0}', " ");
    let marker = RE_MARKER.find(&desc)?;
    let rest = &desc[marker.end()..];
    let block = RE_NEXT_SECTION.split(rest).next().unwrap_or("");

    let mut amounts: Vec<f64> = Vec::new();
    for segment in RE_PACKAGE.split(block).skip(1) {
        let Some(captures) = RE_AMOUNT.captures(segment) else {
            continue;
        };
        let raw = captures.get(1).map(|m| m.as_str()).unwrap_or("");
        let raw = raw.replace(',', "");
        let Ok(mut value) = raw.parse::<f64>() else {
            continue;
        };
        if captures.get(2).is_some() {
            value *= 10000.0;
        }
        amounts.push(value);
    }
    if amounts.is_empty() {
        return None;
    }
    let sum: f64 = amounts.iter().sum();
    // 使用银行家舍入，避免 .5 边界的系统性偏差。
    Some((sum * 100.0).round_ties_even() / 100.0)
}

fn group_thousands(integer: &str) -> String {
    let (sign, digits) = match integer.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", integer),
    };
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    let first = digits.len() % 3;
    if first > 0 {
        out.push_str(&digits[..first]);
    }
    for (i, chunk) in digits.as_bytes()[first..].chunks(3).enumerate() {
        if i > 0 || first > 0 {
            out.push(',');
        }
        // 字节切片来自 ASCII 数字串，安全转为 UTF-8。
        out.push_str(std::str::from_utf8(chunk).unwrap_or(""));
    }
    format!("{sign}{out}")
}

/// 把中标金额（元）格式化为展示文本；无金额返回空串。
pub fn format_winning_amount(value: Option<f64>) -> String {
    let Some(value) = value else {
        return String::new();
    };
    if !value.is_finite() {
        return String::new();
    }
    let rounded = (value * 100.0).round_ties_even() / 100.0;
    if rounded.fract() == 0.0 {
        format!("{}元", group_thousands(&format!("{rounded:.0}")))
    } else {
        let text = format!("{rounded:.2}");
        let (integer, fraction) = text.split_once('.').unwrap_or(("0", "00"));
        format!("{}.{}元", group_thousands(integer), fraction)
    }
}
