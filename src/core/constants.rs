//! 应用常量：接口地址、公告类型字典与检索限制。

pub const BASE_URL: &str = "https://zfcg.czt.fujian.gov.cn";
pub const DEFAULT_CHANNEL: &str = "f582600e-065d-4f35-8966-48a33fa93863";
/// 公告类型 = 全部（与源码完全一致，保留重复的 001054，不擅自去重）。
pub const DEFAULT_NOTICE_TYPE: &str = "59,001056,00101,001062,001051,001031,001032,001021,001022,001023,001024,001025,001026,001029,001004,001006,001054,001033,00105K,001054";
/// 公告类型预设。
pub const NOTICE_TYPE_PROCUREMENT: &str = "00101";
pub const NOTICE_TYPE_RESULT: &str =
    "001021,001022,001023,001024,001025,001026,001029,001004,001006";

/// 站点公告类型字典项（项目公告）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoticeTypeOption {
    /// 接口 `noticeType` 参数的取值（可能是逗号分隔的编码组合）。
    pub code: &'static str,
    /// 界面展示用的中文名称。
    pub label: &'static str,
}

/// 项目公告类型字典，内容来自站点接口
/// `/gpcms/rest/web/v2/index/getDictInfo?dictType=xmcg-noticeType&site=...`。
pub const NOTICE_TYPE_OPTIONS: &[NoticeTypeOption] = &[
    NoticeTypeOption {
        code: DEFAULT_NOTICE_TYPE,
        label: "全部公告",
    },
    NoticeTypeOption {
        code: NOTICE_TYPE_PROCUREMENT,
        label: "采购公告",
    },
    NoticeTypeOption {
        code: NOTICE_TYPE_RESULT,
        label: "结果公告",
    },
    NoticeTypeOption {
        code: "001054,001033,00105K",
        label: "合同公示",
    },
    NoticeTypeOption {
        code: "59",
        label: "采购意向公开",
    },
];

/// 按编码查找公告类型字典项。
pub fn notice_type_option(code: &str) -> Option<&'static NoticeTypeOption> {
    NOTICE_TYPE_OPTIONS
        .iter()
        .find(|option| option.code == code)
}

/// 把中文名称或编码解析为接口编码；无法识别时返回 `None`。
pub fn resolve_notice_type_choice(value: &str) -> Option<&'static str> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    if value == "全部" {
        return Some(DEFAULT_NOTICE_TYPE);
    }
    NOTICE_TYPE_OPTIONS
        .iter()
        .find(|option| option.label == value || option.code == value)
        .map(|option| option.code)
}
pub const PURCHASE_NATURE_SERVICE: &str = "3";
pub const PURCHASE_NATURE_GOODS: &str = "1";
pub const PURCHASE_NATURE_ENGINEERING: &str = "2";
pub const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0 Safari/537.36";
pub const REFERER: &str = "https://zfcg.czt.fujian.gov.cn/maincms-web/xmgg";
pub const REQUEST_TIMEOUT_SECS: u64 = 30;
pub const DEFAULT_RETRY: u32 = 8;
pub const DEFAULT_PAGE_SIZE: i64 = 10;
/// 默认检索开始日期：当前年份的 1 月 1 日。
pub fn default_start_date() -> String {
    format!("{}-01-01", chrono::Local::now().format("%Y"))
}
/// 默认检索结束日期：当前年份的 12 月 31 日。
pub fn default_end_date() -> String {
    format!("{}-12-31", chrono::Local::now().format("%Y"))
}
pub const DEFAULT_PAGE: i64 = 1;
pub const MAX_PAGE_SIZE: i64 = 100;
pub const MAX_RETRY: u32 = 20;
pub const NOTICE_LIST_LIMIT: i64 = 5000;
pub const TASK_LIST_LIMIT: i64 = 200;

/// 站点 RSA 公钥（由原源码 `_RSA_ASCII` 数字列表解码得到，等价 PEM）。
pub const RSA_PUBLIC_KEY_PEM: &str = "-----BEGIN PUBLIC KEY-----\nMIGfMA0GCSqGSIb3DQEBAQUAA4GNADCBiQKBgQCS2TZDs5+orLYCL5SsJ54+bPCV\ns1ZQQwP2RoPkFQF2jcT0HnNNT8ZoQgJTrGwNi5QNTBDoHC4oJesAVYe6DoxXS9Nl\ns8WbGE8ZNgOC5tVv1WVjyBw7k2x72C/qjPoyo/kO7TYl6Qnu4jqW/ImLoup/nsJp\npUznF0YgbyU/dFFNBQIDAQAB\n-----END PUBLIC KEY-----";
