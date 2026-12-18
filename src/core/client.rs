//! 福建省政府采购网公告查询客户端（自动处理签名 + 验证码 + 分页重试）。

use std::path::Path;
use std::thread;
use std::time::Duration;

use reqwest::blocking::Client;
use reqwest::header::{HeaderMap, HeaderValue, REFERER, USER_AGENT};
use serde_json::Value;

use crate::core::captcha::{CaptchaSolver, PaddleCaptchaSolver};
use crate::core::constants::{
    BASE_URL, DEFAULT_CHANNEL, DEFAULT_NOTICE_TYPE, DEFAULT_PAGE, DEFAULT_PAGE_SIZE,
    DEFAULT_RETRY, REFERER as REFERER_URL, REQUEST_TIMEOUT_SECS, USER_AGENT as USER_AGENT_VALUE,
};
use crate::core::record::detail_url;
use crate::core::signature::{now_ms, sign_request};
use crate::error::AppError;

const PATH_SITE_ID: &str = "/gpcms/rest/web/v2/index/getDeploymentSiteId";
const PATH_CAPTCHA: &str = "/gpcms/rest/web/v2/index/getVerify";
const PATH_SEARCH: &str = "/gpcms/rest/web/v2/info/selectInfoForIndex";
const SITE_DOMAIN: &str = "zfcg.czt.fujian.gov.cn";

/// 一次检索请求参数（默认值与原核心 `search()` 一致）。
#[derive(Debug, Clone)]
pub struct SearchQuery {
    pub keyword: String,
    pub purchaser: String,
    pub start: String,
    pub end: String,
    pub purchase_nature: String,
    pub channel: String,
    pub page_size: i64,
    /// 要抓取的站点页码（从 1 开始）。
    pub page: i64,
    pub notice_type: String,
    pub retry: u32,
}

impl Default for SearchQuery {
    fn default() -> Self {
        Self {
            keyword: String::new(),
            purchaser: String::new(),
            start: String::new(),
            end: String::new(),
            purchase_nature: "3".to_string(),
            channel: DEFAULT_CHANNEL.to_string(),
            page_size: DEFAULT_PAGE_SIZE,
            page: DEFAULT_PAGE,
            notice_type: DEFAULT_NOTICE_TYPE.to_string(),
            retry: DEFAULT_RETRY,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SearchResult {
    pub keyword: String,
    pub purchaser: String,
    /// 停止发生在取得第一页 total 之前时为 `None`；正常情况为最后一次成功响应的 total。
    pub total: Option<i64>,
    pub rows: Vec<Value>,
}

pub struct FujianZfcg {
    client: Client,
    base_url: String,
    site_id: Option<String>,
    captcha_solver: Box<dyn CaptchaSolver>,
}

impl FujianZfcg {
    pub fn new(models_dir: impl AsRef<Path>) -> Result<Self, AppError> {
        Self::with_base_url_and_solver(
            BASE_URL,
            Box::new(PaddleCaptchaSolver::new(models_dir.as_ref())),
        )
    }

    pub fn with_base_url_and_solver(
        base_url: &str,
        captcha_solver: Box<dyn CaptchaSolver>,
    ) -> Result<Self, AppError> {
        let mut headers = HeaderMap::new();
        headers.insert(
            USER_AGENT,
            HeaderValue::from_static(USER_AGENT_VALUE),
        );
        headers.insert(REFERER, HeaderValue::from_static(REFERER_URL));
        let client = Client::builder()
            .timeout(Duration::from_secs(REQUEST_TIMEOUT_SECS))
            .cookie_store(true)
            .default_headers(headers)
            .build()?;
        Ok(Self {
            client,
            base_url: base_url.trim_end_matches('/').to_string(),
            site_id: None,
            captcha_solver,
        })
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base_url, path)
    }

    fn signed_get(&self, path: &str, params: &[(String, String)]) -> Result<reqwest::blocking::Response, AppError> {
        let signed = sign_request(path)?;
        let mut query = params.to_vec();
        query.push(("_t".to_string(), now_ms().to_string()));
        let response = self
            .client
            .get(self.url(path))
            .query(&query)
            .header("time", &signed.time)
            .header("url", &signed.url)
            .header("sign", &signed.sign)
            .header("nsssjss", &signed.nsssjss)
            .send()?;
        Ok(response)
    }

    /// 基础 GET：附加 `_t` 与签名头，返回解析后的 JSON（HTTP 状态码非 2xx 也尝试解析，行为对齐原 requests 调用）。
    pub fn api_get(&self, path: &str, params: &[(String, String)]) -> Result<Value, AppError> {
        let response = self.signed_get(path, params)?;
        let status = response.status();
        let text = response.text()?;
        serde_json::from_str(&text).map_err(|e| {
            AppError::Api(format!(
                "接口 {path} 返回非 JSON（HTTP {status}）：{e}；响应片段：{}",
                snippet(&text)
            ))
        })
    }

    /// 获取站点 ID，成功后缓存。
    pub fn get_site_id(&mut self) -> Result<String, AppError> {
        if let Some(id) = &self.site_id {
            return Ok(id.clone());
        }
        let data = self.api_get(
            PATH_SITE_ID,
            &[("domain".to_string(), SITE_DOMAIN.to_string())],
        )?;
        let id_value = data
            .get("data")
            .and_then(|d| d.get("id"))
            .ok_or_else(|| AppError::Api("获取站点 ID 失败：响应缺少 data.id".to_string()))?;
        let id = value_as_string(id_value);
        if id.is_empty() {
            return Err(AppError::Api("获取站点 ID 失败：data.id 为空".to_string()));
        }
        self.site_id = Some(id.clone());
        Ok(id)
    }

    fn fetch_captcha(&self) -> Result<Vec<u8>, AppError> {
        let response = self.signed_get(PATH_CAPTCHA, &[])?;
        let status = response.status();
        if !status.is_success() {
            return Err(AppError::Api(format!("获取验证码失败：HTTP {status}")));
        }
        let bytes = response.bytes()?;
        if bytes.is_empty() {
            return Err(AppError::Api("获取验证码失败：响应内容为空".to_string()));
        }
        Ok(bytes.to_vec())
    }

    fn captcha_code(&mut self) -> Result<String, AppError> {
        let image = self.fetch_captcha()?;
        self.captcha_solver.classify(&image)
    }

    /// 按标题关键词/采购单位检索公告，返回 `{keyword, purchaser, total, rows}`。
    ///
    /// `should_stop` 返回 true 时提前结束（请求开始前、以及验证码重试之间检查）。
    pub fn search(
        &mut self,
        query: &SearchQuery,
        should_stop: &dyn Fn() -> bool,
    ) -> Result<SearchResult, AppError> {
        if query.page_size <= 0 {
            return Err(AppError::InvalidInput("每页条数必须大于 0".to_string()));
        }
        if query.page <= 0 {
            return Err(AppError::InvalidInput("页码必须大于 0".to_string()));
        }
        let site_id = self.get_site_id()?;
        let mut rows: Vec<Value> = Vec::new();
        let mut total: Option<i64> = None;

        if !should_stop() {
            let mut params = build_search_params(&site_id, query, query.page);
            let mut data: Option<Value> = None;
            for attempt in 1..=query.retry {
                if should_stop() {
                    break;
                }
                let code = self.captcha_code()?;
                set_param(&mut params, "verifyCode", code);
                let response = self.api_get(PATH_SEARCH, &params)?;
                if response.get("code").and_then(Value::as_str) == Some("200") {
                    data = Some(response);
                    break;
                }
                log::debug!(
                    "检索接口第 {attempt}/{} 次未成功（关键词：{}，单位：{}），响应 code={:?}",
                    query.retry,
                    display_or_all(&query.keyword),
                    display_or_all(&query.purchaser),
                    response.get("code")
                );
                if attempt < query.retry {
                    thread::sleep(Duration::from_millis(500));
                }
            }
            let Some(data) = data else {
                if !should_stop() {
                    return Err(AppError::Captcha(format!(
                        "验证码重试 {} 次仍失败（关键词：{}，单位：{}）",
                        query.retry,
                        display_or_all(&query.keyword),
                        display_or_all(&query.purchaser)
                    )));
                }
                return Ok(SearchResult {
                    keyword: query.keyword.clone(),
                    purchaser: query.purchaser.clone(),
                    total: None,
                    rows: Vec::new(),
                });
            };
            let body = data
                .get("data")
                .ok_or_else(|| AppError::Api("检索接口响应缺少 data 字段".to_string()))?;
            let page_total = body
                .get("total")
                .and_then(parse_total)
                .ok_or_else(|| AppError::Api("检索接口响应缺少有效的 data.total".to_string()))?;
            let page_rows = body
                .get("rows")
                .and_then(Value::as_array)
                .ok_or_else(|| AppError::Api("检索接口响应缺少 data.rows 数组".to_string()))?;
            total = Some(page_total);
            rows.extend(page_rows.iter().cloned());
        }

        Ok(SearchResult {
            keyword: query.keyword.clone(),
            purchaser: query.purchaser.clone(),
            total,
            rows,
        })
    }

    pub fn detail_url(&self, row: &Value) -> String {
        detail_url(row)
    }
}

fn display_or_all(value: &str) -> &str {
    if value.is_empty() { "全部" } else { value }
}

fn snippet(text: &str) -> String {
    let cleaned: String = text.chars().take(300).collect();
    cleaned.replace(['\r', '\n'], " ")
}

fn value_as_string(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

fn parse_total(value: &Value) -> Option<i64> {
    match value {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Value::String(s) => s.trim().parse::<i64>().ok(),
        _ => None,
    }
}

fn set_param(params: &mut Vec<(String, String)>, key: &str, value: String) {
    if let Some(pair) = params.iter_mut().find(|(k, _)| k == key) {
        pair.1 = value;
    } else {
        params.push((key.to_string(), value));
    }
}

fn build_search_params(site_id: &str, query: &SearchQuery, page: i64) -> Vec<(String, String)> {
    let pairs: [(&str, String); 19] = [
        ("channel", query.channel.clone()),
        ("currPage", page.to_string()),
        ("pageSize", query.page_size.to_string()),
        ("siteId", site_id.to_string()),
        ("noticeType", query.notice_type.clone()),
        ("organizationForm", "!4".to_string()),
        ("purchaseNature", query.purchase_nature.clone()),
        ("title", query.keyword.clone()),
        ("region", String::new()),
        ("regionCode", String::new()),
        ("cityOrArea", String::new()),
        ("purchaseManner", String::new()),
        ("openTenderCode", String::new()),
        ("purchaser", query.purchaser.clone()),
        ("agency", String::new()),
        ("operationStartTime", query.start.clone()),
        ("operationEndTime", query.end.clone()),
        ("verifyCode", String::new()),
        ("selectTimeName", String::new()),
    ];
    pairs
        .into_iter()
        .map(|(key, value)| (key.to_string(), value))
        .collect()
}
