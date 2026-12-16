//! 检索条件解析：关键词（换行、中英文逗号、顿号、分号分隔）与采购单位指令。

use std::sync::LazyLock;

use regex::Regex;

static SPLIT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[\n\r，,、;；]+").expect("valid regex"));

/// 关键词输入框中的采购单位指令，例如 `采购单位：福建医科大学`（`单位：` 亦可）。
static PURCHASER_DIRECTIVE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:采购单位|单位)\s*[：:]\s*([^\n\r，,、;；]*)").expect("valid regex")
});

/// 把输入解析为关键词列表；保留原顺序，去掉空项与首尾空白。
pub fn parse_keywords(text: &str) -> Vec<String> {
    SPLIT
        .split(text)
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

/// 一次检索输入解析后的条件：标题关键词与采购单位（为空表示不按采购单位筛选）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchConditions {
    pub keywords: Vec<String>,
    pub purchaser: String,
}

/// 解析关键词输入框：普通文本按分隔符拆成标题关键词；
/// `采购单位：xxx`（或 `单位：xxx`）指令会从关键词文本中移除并作为采购单位，
/// 指令可单独一行，也可与关键词用分隔符写在同一行。多处指令以最后一处非空值为准。
pub fn parse_search_conditions(text: &str) -> SearchConditions {
    let mut purchaser = String::new();
    let mut remaining = String::with_capacity(text.len());
    let mut cursor = 0;
    for captures in PURCHASER_DIRECTIVE.captures_iter(text) {
        let Some(matched) = captures.get(0) else {
            continue;
        };
        if let Some(value) = captures.get(1) {
            let value = value.as_str().trim();
            if !value.is_empty() {
                purchaser = value.to_owned();
            }
        }
        remaining.push_str(&text[cursor..matched.start()]);
        remaining.push('\n');
        cursor = matched.end();
    }
    remaining.push_str(&text[cursor..]);

    SearchConditions {
        keywords: parse_keywords(&remaining),
        purchaser,
    }
}
