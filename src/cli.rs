//! 命令行入口：提供关键词/采购单位检索、结果去重与 CSV 导出。

use std::ffi::OsString;
use std::path::PathBuf;

use crate::core::captcha::verify_model_files;
use crate::core::client::{FujianZfcg, SearchQuery};
use crate::core::constants::{
    DEFAULT_NOTICE_TYPE, DEFAULT_PAGE, DEFAULT_PAGE_SIZE, DEFAULT_RETRY, default_end_date,
    default_start_date, resolve_notice_type_choice,
};
use crate::core::record::{NoticeRecord, dedupe_and_sort_records, row_to_record};
use crate::storage::exporter::export_records_csv;
use crate::storage::paths::AppPaths;

const DEFAULT_OUT: &str = "结果.csv";

#[derive(Debug, Clone, PartialEq, Eq)]
struct CliArgs {
    keywords: Vec<String>,
    unit: String,
    start: String,
    end: String,
    purchase_nature: String,
    notice_type: String,
    page_size: i64,
    page: i64,
    out: String,
}

#[derive(Debug)]
enum Parsed {
    Help,
    Run(CliArgs),
}

fn usage() -> &'static str {
    "用法: fujian-zfcg-cli [--keywords 关键词 [关键词 ...]] [--unit 采购单位]\n       [--start YYYY-MM-DD] [--end YYYY-MM-DD] [--purchase-nature 1|2|3]\n       [--notice-type 公告类型] [--page-size N] [--page N] [--out CSV路径]"
}

fn help_text() -> String {
    format!(
        "福建省政府采购网公告查询（档案/服务类）\n\n{}\n\n选项：\n  -h, --help            显示帮助并退出\n  --keywords 关键词...   标题关键词，可多个（与 --unit 至少填一个）\n  --unit 采购单位        采购单位名称，可只填单位、不填关键词\n  --start 日期           发布时间起（默认当年 1 月 1 日）\n  --end 日期             发布时间止（默认当年 12 月 31 日）\n  --purchase-nature 品目 1=货物 2=工程 3=服务（默认 3）\n  --notice-type 类型     公告类型中文名或编码（默认 全部公告）\n                         可选：全部公告、采购公告、结果公告、合同公示、采购意向公开\n  --page-size N          每页条数（默认 {DEFAULT_PAGE_SIZE}）\n  --page N               页码（默认 {DEFAULT_PAGE}）\n  --out 路径             输出 CSV 文件路径（默认 {DEFAULT_OUT}）",
        usage()
    )
}

fn next_value(args: &[String], index: &mut usize, flag: &str) -> Result<String, String> {
    *index += 1;
    args.get(*index)
        .cloned()
        .ok_or_else(|| format!("argument {flag}: expected one argument"))
}

fn parse_int(value: &str, flag: &str) -> Result<i64, String> {
    value
        .parse::<i64>()
        .map_err(|_| format!("argument {flag}: invalid int value: '{value}'"))
}

fn parse_args(args: &[String]) -> Result<Parsed, String> {
    let mut parsed = CliArgs {
        keywords: Vec::new(),
        unit: String::new(),
        start: default_start_date(),
        end: default_end_date(),
        purchase_nature: "3".to_string(),
        notice_type: DEFAULT_NOTICE_TYPE.to_string(),
        page_size: DEFAULT_PAGE_SIZE,
        page: DEFAULT_PAGE,
        out: DEFAULT_OUT.to_string(),
    };
    let mut i = 0usize;
    while i < args.len() {
        let flag = args[i].as_str();
        match flag {
            "-h" | "--help" => return Ok(Parsed::Help),
            "--keywords" => {
                let start = parsed.keywords.len();
                i += 1;
                while i < args.len() && !args[i].starts_with("--") {
                    parsed.keywords.push(args[i].clone());
                    i += 1;
                }
                if parsed.keywords.len() == start {
                    return Err("argument --keywords: expected at least one argument".to_string());
                }
                continue;
            }
            "--unit" => parsed.unit = next_value(args, &mut i, "--unit")?,
            "--start" => parsed.start = next_value(args, &mut i, "--start")?,
            "--end" => parsed.end = next_value(args, &mut i, "--end")?,
            "--purchase-nature" => {
                let value = next_value(args, &mut i, "--purchase-nature")?;
                if !matches!(value.as_str(), "1" | "2" | "3") {
                    return Err(format!(
                        "argument --purchase-nature: invalid choice: '{value}' (choose from '1', '2', '3')"
                    ));
                }
                parsed.purchase_nature = value;
            }
            "--notice-type" => {
                let value = next_value(args, &mut i, "--notice-type")?;
                parsed.notice_type = resolve_notice_type_choice(&value)
                    .map(str::to_string)
                    .unwrap_or(value);
            }
            "--page-size" => {
                let value = next_value(args, &mut i, "--page-size")?;
                parsed.page_size = parse_int(&value, "--page-size")?;
            }
            "--page" => {
                let value = next_value(args, &mut i, "--page")?;
                parsed.page = parse_int(&value, "--page")?;
            }
            "--out" => parsed.out = next_value(args, &mut i, "--out")?,
            other => return Err(format!("unrecognized arguments: {other}")),
        }
        i += 1;
    }
    if parsed.keywords.is_empty() && parsed.unit.is_empty() {
        return Err("--keywords 与 --unit 至少指定一个".to_string());
    }
    Ok(Parsed::Run(parsed))
}

fn with_time(date: &str, time: &str) -> String {
    if date.is_empty() {
        String::new()
    } else {
        format!("{date} {time}")
    }
}

/// CLI 主入口：返回进程退出码。
pub fn run_cli<I>(args: I) -> i32
where
    I: IntoIterator<Item = OsString>,
{
    let args: Vec<String> = args
        .into_iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let parsed = match parse_args(&args) {
        Ok(Parsed::Help) => {
            println!("{}", help_text());
            return 0;
        }
        Ok(Parsed::Run(args)) => args,
        Err(message) => {
            eprintln!("error: {message}\n\n{}", usage());
            return 2;
        }
    };
    run_search_cli(&parsed)
}

fn run_search_cli(args: &CliArgs) -> i32 {
    let paths = match AppPaths::from_current_exe() {
        Ok(paths) => paths,
        Err(error) => {
            eprintln!("错误：{error}");
            return 1;
        }
    };
    let models_dir = paths.models_dir();
    if let Err(error) = verify_model_files(&models_dir) {
        eprintln!("错误：{error}");
        return 1;
    }
    let mut client = match FujianZfcg::new(&models_dir) {
        Ok(client) => client,
        Err(error) => {
            eprintln!("错误：{error}");
            return 1;
        }
    };
    let queries = if args.keywords.is_empty() {
        vec![String::new()]
    } else {
        args.keywords.clone()
    };
    let mut records: Vec<NoticeRecord> = Vec::new();
    for keyword in &queries {
        let query = SearchQuery {
            keyword: keyword.clone(),
            purchaser: args.unit.clone(),
            start: with_time(&args.start, "00:00:00"),
            end: with_time(&args.end, "23:59:59"),
            purchase_nature: args.purchase_nature.clone(),
            page_size: args.page_size,
            page: args.page,
            notice_type: args.notice_type.clone(),
            retry: DEFAULT_RETRY,
            ..SearchQuery::default()
        };
        let result = match client.search(&query, &|| false) {
            Ok(result) => result,
            Err(error) => {
                eprintln!("错误：{error}");
                return 1;
            }
        };
        let keyword_display = if keyword.is_empty() {
            "全部"
        } else {
            keyword
        };
        let unit_display = if args.unit.is_empty() {
            "全部"
        } else {
            args.unit.as_str()
        };
        let total_display = result
            .total
            .map(|v| v.to_string())
            .unwrap_or_else(|| "None".to_string());
        println!(
            "[关键词:{keyword_display} | 单位:{unit_display}] 命中 {total_display} 条，已取 {} 条",
            result.rows.len()
        );
        for row in &result.rows {
            records.push(row_to_record(keyword, row));
        }
    }
    let records = dedupe_and_sort_records(records);
    let out_path = PathBuf::from(&args.out);
    match export_records_csv(&records, &out_path) {
        Ok(_) => {
            println!("\n共 {} 条（去重后），已保存：{}", records.len(), args.out);
            0
        }
        Err(error) => {
            eprintln!("错误：{error}");
            1
        }
    }
}
