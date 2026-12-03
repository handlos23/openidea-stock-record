//! Stock Record for OpenIDEA.
//!
//! The HTML view owns only presentation. Stock data, settings, networking and
//! alert state live in OpenIDEA's persistent plugin storage so idle reclaim and
//! IDE restarts do not lose them.

use std::collections::{BTreeMap, HashMap};
use std::time::{SystemTime, UNIX_EPOCH};

use encoding_rs::GBK;
use openidea_plugin::host::{self, storage};
use openidea_plugin::views::{Body, View, ViewEvent, Viewport, Views};
use openidea_plugin::{
    Error, HttpRequest, Invocation, LogLevel, NotificationLevel, Plugin, register_plugin,
};
use pinyin::ToPinyin;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const VIEW: &str = "stock-record";
const STOCKS_KEY: &str = "stocks.v1";
const SETTINGS_KEY: &str = "settings.v1";
const WECHAT_KEY: &str = "wechat.v1";
// Keep the implementation for a future release without sending hidden alerts.
const WECHAT_FEATURE_ENABLED: bool = false;
const QUOTES_URL: &str = "https://qt.gtimg.cn/q=";
const KLINE_URL: &str = "https://web.ifzq.gtimg.cn/appstock/app/fqkline/get?param=";
const MINUTE_KLINE_URL: &str = "https://ifzq.gtimg.cn/appstock/app/kline/mkline?param=";
const FIVE_DAY_URL: &str = "https://web.ifzq.gtimg.cn/appstock/app/day/query?code=";
const KLINE_POINTS: usize = 120;
const FIVE_DAY_SESSIONS: usize = 5;
const MARKET_INDICES: &[(&str, &str, &str)] = &[
    ("sh000001", "上证指数", "a"),
    ("sz399001", "深证成指", "a"),
    ("sz399006", "创业板指", "a"),
    ("sh000300", "沪深300", "a"),
    ("sh000016", "上证50", "a"),
    ("sh000688", "科创50", "a"),
    ("bj899050", "北证50", "a"),
    ("hkHSI", "恒生指数", "hk"),
    ("hkHSCEI", "恒生中国企业指数", "hk"),
    ("hkHSTECH", "恒生科技指数", "hk"),
];
const WECHAT_TOKEN_URL: &str = "https://api.weixin.qq.com/cgi-bin/token?grant_type=client_credential";
const WECHAT_SEND_URL: &str = "https://api.weixin.qq.com/cgi-bin/message/template/send?access_token=";
const MAX_STOCKS: usize = 100;
const PAGE: &str = include_str!("page.html");

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Stock {
    pub id: String,
    pub code: String,
    pub name: String,
    pub current_price: f64,
    pub buy_price: f64,
    pub sell_price: f64,
    pub shares: f64,
    pub alert_price: f64,
    pub buy_alert_price: f64,
    pub alerts_enabled: bool,
    pub holding: bool,
    pub change: f64,
    pub change_percent: f64,
    pub high: f64,
    pub low: f64,
    pub turnover_rate: f64,
    pub volume_ratio: f64,
    pub average_price: f64,
    pub updated_at: String,
    /// The active condition, used to notify once rather than on every refresh.
    pub active_alert: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub auto_refresh: bool,
    pub notifications: bool,
    pub language: String,
    pub column_widths: BTreeMap<String, u32>,
    pub sort_key: String,
    pub sort_direction: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            auto_refresh: true,
            notifications: true,
            language: "en".into(),
            column_widths: BTreeMap::new(),
            sort_key: String::new(),
            sort_direction: "asc".into(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct WechatConfig {
    pub enabled: bool,
    pub app_id: String,
    pub app_secret: String,
    pub open_id: String,
    pub template_id: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Quote {
    pub code: String,
    pub name: String,
    pub now: f64,
    pub change: f64,
    pub change_percent: f64,
    pub high: f64,
    pub low: f64,
    pub turnover_rate: f64,
    pub volume_ratio: f64,
    pub average_price: f64,
    pub time: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketQuote {
    pub code: String,
    pub name: String,
    pub market: String,
    pub available: bool,
    pub current_price: f64,
    pub change: f64,
    pub change_percent: f64,
    pub high: f64,
    pub low: f64,
    pub updated_at: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KlinePoint {
    pub date: String,
    pub open: f64,
    pub close: f64,
    pub high: f64,
    pub low: f64,
    pub volume: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KlinePeriod {
    Minute,
    Day,
    Week,
    Month,
    FiveDay,
}

impl KlinePeriod {
    fn parse(value: &str) -> Result<Self, Error> {
        match value {
            "m1" => Ok(Self::Minute),
            "day" => Ok(Self::Day),
            "week" => Ok(Self::Week),
            "month" => Ok(Self::Month),
            "5day" => Ok(Self::FiveDay),
            _ => Err(invalid("K 线周期不正确")),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Minute => "m1",
            Self::Day => "day",
            Self::Week => "week",
            Self::Month => "month",
            Self::FiveDay => "5day",
        }
    }

    fn record_keys(self) -> &'static [&'static str] {
        match self {
            Self::Minute => &["m1"],
            Self::Day => &["qfqday", "day"],
            Self::Week => &["qfqweek", "week"],
            Self::Month => &["qfqmonth", "month"],
            // Five-day trends use a separate minute-series endpoint.
            Self::FiveDay => &[],
        }
    }

    fn fetch_count(self) -> usize {
        KLINE_POINTS
    }
}

#[derive(Default)]
pub struct StockRecord;

fn invalid(message: impl Into<String>) -> Error {
    Error::Invalid(message.into())
}

fn json_error(error: serde_json::Error) -> Error {
    invalid(format!("数据格式错误：{error}"))
}

fn is_han(ch: char) -> bool {
    matches!(ch as u32, 0x3400..=0x4dbf | 0x4e00..=0x9fff | 0xf900..=0xfaff | 0x20000..=0x2fa1f)
}

/// Converts display text only. Stored Chinese names remain unchanged.
fn pinyin_text(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    for ch in text.chars() {
        let char_text = ch.to_string();
        if let Some(pinyin) = char_text.as_str().to_pinyin().next().flatten() {
            if result.chars().last().is_some_and(|last| !last.is_whitespace()) {
                result.push(' ');
            }
            result.push_str(pinyin.plain());
            result.push(' ');
        } else if is_han(ch) {
            result.push('?');
        } else {
            result.push(ch);
        }
    }
    result.trim().to_owned()
}

/// Translates backend messages without modifying stored data.
fn display_text(text: &str, language: &str) -> String {
    if language == "pinyin" {
        return pinyin_text(text);
    }
    if language != "en" {
        return text.to_owned();
    }
    if text.contains('；') {
        return text.split('；').map(|part| display_text(part, language)).collect::<Vec<_>>().join("; ");
    }
    let direct = match text {
        "股票代码只能包含英文字母和数字" => "Stock codes may contain only letters and digits.",
        "股票代码格式不正确，例如 600519、sh600519、sz000001 或 hk00700" => {
            "Invalid stock code. Examples: 600519, sh600519, sz000001, or hk00700."
        }
        "数值必须是有限数字" => "Numeric values must be finite.",
        "买入价、卖出价、持仓数量和买入提醒价不能为负数" => {
            "Buy price, sell price, shares, and buy alert price cannot be negative."
        }
        "股票名称不能超过 64 个字符" => "Stock names cannot exceed 64 characters.",
        "股票记录 ID 格式不正确" => "Invalid stock record ID.",
        "要修改的记录不存在" => "The stock record to edit does not exist.",
        "要删除的记录不存在" => "The stock record to delete does not exist.",
        "本地股票记录数量异常" => "The local stock record count is invalid.",
        "请先添加股票" => "Add a stock first.",
        "保存成功，点击刷新获取最新行情" => "Saved. Refresh quotes to fetch the latest data.",
        "删除成功" => "Stock deleted.",
        "设置已保存" => "Settings saved.",
        "行情已刷新" => "Quotes refreshed.",
        "K 线服务返回了无法识别的数据" => "The K-line service returned an unrecognized response.",
        "K 线服务返回错误" => "The K-line service returned an error.",
        "未获取到 K 线数据" => "No K-line data returned.",
        "5 日图服务返回了无法识别的数据" => "The five-day trend service returned an unrecognized response.",
        "5 日图服务返回错误" => "The five-day trend service returned an error.",
        "未获取到 5 日图数据" => "No five-day trend data returned.",
        "缺少 K 线请求 ID" => "Missing K-line request ID.",
        "K 线周期不正确" => "Invalid K-line period.",
        "分钟 K 线暂不支持港股" => "1-minute candlesticks are not currently available for Hong Kong stocks.",
        "微信配置已保存" => "WeChat settings saved.",
        "微信测试消息已发送" => "WeChat test message sent.",
        "微信提醒发送失败" => "WeChat alert delivery failed.",
        "缺少股票数据" => "Missing stock data.",
        "缺少记录 ID" => "Missing record ID.",
        "缺少设置" => "Missing settings.",
        "缺少页面日志事件" => "Missing view log event.",
        "页面日志事件格式不正确" => "Invalid view log event.",
        "页面消息缺少 op" => "The view message is missing op.",
        "微信网络请求失败，请检查网络连接和 api.weixin.qq.com 权限" => {
            "WeChat network request failed. Check the network connection and api.weixin.qq.com permission."
        }
        "微信服务返回了非 UTF-8 数据" => "WeChat returned non-UTF-8 data.",
        "微信服务返回了无法识别的数据" => "WeChat returned an unrecognized response.",
        "微信测试消息发送成功" => "WeChat test message sent successfully.",
        _ => return display_dynamic_text(text),
    };
    direct.to_owned()
}

fn display_dynamic_text(text: &str) -> String {
    if let Some(detail) = text.strip_prefix("数据格式错误：") {
        return format!("Data format error: {detail}");
    }
    if let Some(rest) = text.strip_prefix("股票代码 ") {
        if let Some(code) = rest.strip_suffix(" 已存在") {
            return format!("Stock code {code} already exists.");
        }
    }
    if let Some(rest) = text.strip_prefix("最多保存 ") {
        if let Some(count) = rest.strip_suffix(" 条股票记录") {
            return format!("You can save up to {count} stock records.");
        }
    }
    if let Some(status) = text.strip_prefix("行情服务返回 HTTP ") {
        return format!("Quote service returned HTTP {status}.");
    }
    if let Some(title) = text.strip_prefix("股价提醒：") {
        return format!("Price alert: {title}");
    }
    if let Some(rest) = text.strip_prefix("现价 ") {
        if let Some((current, target)) = rest.split_once(" 高于卖出提醒价 ") {
            return format!("Current price {current} is above the sell alert price {target}.");
        }
        if let Some((current, target)) = rest.split_once(" 低于买入提醒价 ") {
            return format!("Current price {current} is below the buy alert price {target}.");
        }
    }
    if let Some(rest) = text.strip_prefix("未获取到 ") {
        if let Some(codes) = rest.strip_suffix(" 的行情") {
            return format!("No quotes returned for {codes}.");
        }
    }
    if let Some(status) = text.strip_prefix("K 线服务返回 HTTP ") {
        return format!("K-line service returned HTTP {status}");
    }
    if let Some(status) = text.strip_prefix("5 日图服务返回 HTTP ") {
        return format!("Five-day trend service returned HTTP {status}");
    }
    if let Some(detail) = text.strip_prefix("微信提醒发送失败：") {
        return format!("WeChat alert delivery failed: {}", display_text(detail, "en"));
    }
    if let Some(status) = text.strip_prefix("微信服务返回 HTTP ") {
        return format!("WeChat returned HTTP {status}.");
    }
    if let Some(operation) = text.strip_prefix("未知页面操作：") {
        return format!("Unknown view operation: {operation}");
    }
    text.to_owned()
}

/// ASCII operation names keep diagnostics searchable in either UI language.
/// Never include stock names, prices, share counts or full view payloads here.
fn operation_log(message: &str) {
    host::log(LogLevel::Info, &format!("stock-record {message}"));
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Accepts explicit Tencent codes (sh600519, sz000001, bj920001, hk00700) and
/// infers the market for six-digit mainland codes.
pub fn normalize_code(input: &str) -> Result<String, Error> {
    let code = input.trim().to_ascii_lowercase();
    if !code.is_ascii() {
        return Err(invalid("股票代码只能包含英文字母和数字"));
    }
    if code.len() >= 2 {
        let (prefix, digits) = code.split_at(2);
        let mainland = matches!(prefix, "sh" | "sz" | "bj") && digits.len() == 6;
        let hong_kong = prefix == "hk" && digits.len() == 5;
        if (mainland || hong_kong) && digits.bytes().all(|b| b.is_ascii_digit()) {
            return Ok(code);
        }
    }
    if code.len() == 6 && code.bytes().all(|b| b.is_ascii_digit()) {
        let prefix = if code.starts_with('5') || code.starts_with('6') || code.starts_with("900") {
            "sh"
        } else if code.starts_with('4') || code.starts_with('8') || code.starts_with("92") {
            "bj"
        } else {
            "sz"
        };
        return Ok(format!("{prefix}{code}"));
    }
    Err(invalid("股票代码格式不正确，例如 600519、sh600519、sz000001 或 hk00700"))
}

fn validate_stock(stock: &Stock) -> Result<(), Error> {
    let numbers = [
        stock.current_price,
        stock.buy_price,
        stock.sell_price,
        stock.shares,
        stock.alert_price,
        stock.buy_alert_price,
        stock.change,
        stock.change_percent,
        stock.high,
        stock.low,
        stock.turnover_rate,
        stock.volume_ratio,
        stock.average_price,
    ];
    if numbers.into_iter().any(|n| !n.is_finite()) {
        return Err(invalid("数值必须是有限数字"));
    }
    if stock.buy_price < 0.0 || stock.sell_price < 0.0 || stock.shares < 0.0 || stock.buy_alert_price < 0.0 {
        return Err(invalid("买入价、卖出价、持仓数量和买入提醒价不能为负数"));
    }
    if stock.name.chars().count() > 64 {
        return Err(invalid("股票名称不能超过 64 个字符"));
    }
    if stock.id.len() > 80 || !stock.id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        return Err(invalid("股票记录 ID 格式不正确"));
    }
    Ok(())
}

fn next_id(stocks: &[Stock]) -> String {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let mut id = format!("s{nanos:x}");
    let mut suffix = 0usize;
    while stocks.iter().any(|s| s.id == id) {
        suffix += 1;
        id = format!("s{nanos:x}-{suffix:x}");
    }
    id
}

fn upsert(stocks: &mut Vec<Stock>, mut stock: Stock) -> Result<(), Error> {
    stock.code = normalize_code(&stock.code)?;
    stock.name = stock.name.trim().to_owned();
    validate_stock(&stock)?;
    if stocks.iter().any(|s| s.code == stock.code && s.id != stock.id) {
        return Err(invalid(format!("股票代码 {} 已存在", stock.code)));
    }

    if stock.id.is_empty() {
        if stocks.len() >= MAX_STOCKS {
            return Err(invalid(format!("最多保存 {MAX_STOCKS} 条股票记录")));
        }
        stock.id = next_id(stocks);
        stocks.push(stock);
        return Ok(());
    }

    let index = stocks.iter().position(|s| s.id == stock.id).ok_or_else(|| invalid("要修改的记录不存在"))?;
    stock.active_alert = if stocks[index].code == stock.code { stocks[index].active_alert.clone() } else { String::new() };
    stocks[index] = stock;
    Ok(())
}

fn load_stocks() -> Result<Vec<Stock>, Error> {
    let Some(text) = storage::get(STOCKS_KEY)? else { return Ok(Vec::new()) };
    let stocks: Vec<Stock> = serde_json::from_str(&text).map_err(json_error)?;
    if stocks.len() > MAX_STOCKS {
        return Err(invalid("本地股票记录数量异常"));
    }
    Ok(stocks)
}

fn save_stocks(stocks: &[Stock]) -> Result<(), Error> {
    storage::set(STOCKS_KEY, &serde_json::to_string(stocks).map_err(json_error)?)
}

fn load_settings() -> Result<Settings, Error> {
    storage::get(SETTINGS_KEY)?.map_or(Ok(Settings::default()), |text| serde_json::from_str(&text).map_err(json_error))
}

fn save_settings(settings: &Settings) -> Result<(), Error> {
    let mut settings = settings.clone();
    if !matches!(settings.language.as_str(), "en" | "zh-CN" | "pinyin") {
        settings.language = "en".into();
    }
    settings.column_widths = std::mem::take(&mut settings.column_widths)
        .into_iter()
        .filter(|(key, width)| {
            matches!(
                key.as_str(),
                "name" | "currentPrice" | "change" | "highLow" | "cost" | "profit" | "alerts" | "metrics" | "updatedAt" | "actions"
            ) && (60..=600).contains(width)
        })
        .collect();
    if !matches!(
        settings.sort_key.as_str(),
        "" | "name" | "currentPrice" | "changePercent" | "high" | "buyPrice" | "profit" | "alertPrice" | "turnoverRate" | "updatedAt"
    ) {
        settings.sort_key.clear();
    }
    if !matches!(settings.sort_direction.as_str(), "asc" | "desc") || settings.sort_key.is_empty() {
        settings.sort_direction = "asc".into();
    }
    storage::set(SETTINGS_KEY, &serde_json::to_string(&settings).map_err(json_error)?)
}

fn load_wechat() -> Result<WechatConfig, Error> {
    storage::get(WECHAT_KEY)?.map_or(Ok(WechatConfig::default()), |text| serde_json::from_str(&text).map_err(json_error))
}

fn save_wechat(config: &WechatConfig) -> Result<(), Error> {
    storage::set(WECHAT_KEY, &serde_json::to_string(config).map_err(json_error)?)
}

fn trim_wechat(config: &mut WechatConfig) {
    config.app_id = config.app_id.trim().to_owned();
    config.app_secret = config.app_secret.trim().to_owned();
    config.open_id = config.open_id.trim().to_owned();
    config.template_id = config.template_id.trim().to_owned();
}

fn validate_wechat(config: &WechatConfig, require_all: bool) -> Result<(), Error> {
    let fields = [
        ("AppID", &config.app_id, 64),
        ("AppSecret", &config.app_secret, 128),
        ("OpenID", &config.open_id, 128),
        ("模板 ID", &config.template_id, 128),
    ];
    if require_all && fields.iter().any(|(_, value, _)| value.is_empty()) {
        return Err(invalid("请完整填写 AppID、AppSecret、OpenID 和模板 ID"));
    }
    for (name, value, max) in fields {
        if !value.is_empty()
            && (value.len() > max || !value.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
        {
            return Err(invalid(format!("微信{name}格式不正确")));
        }
    }
    Ok(())
}

fn wechat_input(value: &Value) -> Result<WechatConfig, Error> {
    let raw = value.get("wechat").cloned().ok_or_else(|| invalid("缺少微信配置"))?;
    let mut config: WechatConfig = serde_json::from_value(raw).map_err(json_error)?;
    trim_wechat(&mut config);
    let clear_secret = value.get("clearSecret").and_then(Value::as_bool).unwrap_or(false);
    if clear_secret {
        config.app_secret.clear();
    } else if config.app_secret.is_empty() {
        config.app_secret = load_wechat()?.app_secret;
    }
    Ok(config)
}

fn wechat_public(config: &WechatConfig) -> Value {
    json!({
        "enabled": config.enabled,
        "appId": config.app_id,
        "openId": config.open_id,
        "templateId": config.template_id,
        "secretConfigured": !config.app_secret.is_empty(),
    })
}

fn url_component(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            output.push(char::from(byte));
        } else {
            output.push_str(&format!("%{byte:02X}"));
        }
    }
    output
}

fn wechat_json(request: HttpRequest) -> Result<Value, Error> {
    let response = host::fetch(&request)
        .map_err(|_| Error::Failed("微信网络请求失败，请检查网络连接和 api.weixin.qq.com 权限".into()))?;
    if response.status != 200 {
        return Err(Error::Failed(format!("微信服务返回 HTTP {}", response.status)));
    }
    let text = String::from_utf8(response.body).map_err(|_| Error::Failed("微信服务返回了非 UTF-8 数据".into()))?;
    serde_json::from_str(&text).map_err(|_| Error::Failed("微信服务返回了无法识别的数据".into()))
}

fn wechat_api_error(value: &Value) -> Error {
    let code = value.get("errcode").and_then(Value::as_i64).unwrap_or(-1);
    let message = value.get("errmsg").and_then(Value::as_str).unwrap_or("未知错误");
    Error::Failed(format!("微信接口错误 {code}：{message}"))
}

fn wechat_access_token(config: &WechatConfig) -> Result<String, Error> {
    let url = format!(
        "{}&appid={}&secret={}",
        WECHAT_TOKEN_URL,
        url_component(&config.app_id),
        url_component(&config.app_secret)
    );
    let mut request = HttpRequest::get(&url);
    request.timeout_ms = Some(5_000);
    let value = wechat_json(request)?;
    value
        .get("access_token")
        .and_then(Value::as_str)
        .filter(|token| !token.is_empty() && token.len() <= 2_048)
        .map(str::to_owned)
        .ok_or_else(|| wechat_api_error(&value))
}

fn wechat_data(stock: &Stock, key: &str, message: &str, language: &str) -> Value {
    let has_sell = key.split('+').any(|part| part == "sell");
    let has_buy = key.split('+').any(|part| matches!(part, "buy" | "sell-alert-buy"));
    let first = if key == "test" {
        "Stock Record 微信测试消息".to_owned()
    } else {
        let source = match (has_sell, has_buy) {
            (true, false) => "今天持有的",
            (false, true) => "今天看好的",
            _ => "股价",
        };
        let identity = if stock.name.is_empty() { stock.code.clone() } else { format!("{}_{}", stock.code, stock.name) };
        format!("{source}股票：{identity}")
    };
    let remark = if key == "test" { message.to_owned() } else {
        let operation = match (has_sell, has_buy) {
            (true, false) => "卖",
            (false, true) => "买",
            _ => "卖 / 买",
        };
        format!("{operation}：{message}")
    };
    json!({
        "first": { "value": display_text(&first, language), "color": "#FF0000" },
        "keyword1": { "value": format!("{:.2}", stock.current_price), "color": "#FF0000" },
        "keyword2": {
            "value": display_text(&format!("涨跌为{:.2}，涨跌幅度为：{:.2}%", stock.change, stock.change_percent), language),
            "color": "#173177"
        },
        "remark": { "value": display_text(&remark, language), "color": "#173177" },
    })
}

fn send_wechat_messages(config: &WechatConfig, messages: &[Value]) -> Result<(), Error> {
    if messages.is_empty() {
        return Ok(());
    }
    validate_wechat(config, true)?;
    operation_log(&format!("wechat stage=access_token messages={}", messages.len()));
    let token = wechat_access_token(config)?;
    operation_log("wechat stage=send access_token=ok");
    for data in messages {
        let body = json!({ "touser": config.open_id, "template_id": config.template_id, "data": data }).to_string();
        let url = format!("{}{}", WECHAT_SEND_URL, url_component(&token));
        let mut request = HttpRequest::post(&url, body).header("Content-Type", "application/json; charset=utf-8");
        request.timeout_ms = Some(5_000);
        let response = wechat_json(request)?;
        if response.get("errcode").and_then(Value::as_i64).unwrap_or(0) != 0 {
            return Err(wechat_api_error(&response));
        }
    }
    operation_log("wechat stage=complete send=ok");
    Ok(())
}

fn send_wechat_test(config: &WechatConfig) -> Result<(), Error> {
    validate_wechat(config, true)?;
    let language = load_settings()?.language;
    let stock = Stock {
        code: "sh600519".into(),
        name: "贵州茅台".into(),
        current_price: 1_500.00,
        change: 3.36,
        change_percent: 0.23,
        ..Stock::default()
    };
    let data = wechat_data(&stock, "test", "微信测试消息发送成功", &language);
    send_wechat_messages(config, &[data])
}

fn number(values: &[&str], index: usize) -> f64 {
    values.get(index).and_then(|v| v.parse::<f64>().ok()).filter(|n| n.is_finite()).unwrap_or(0.0)
}

fn format_quote_time(value: &str) -> String {
    if value.len() == 14 && value.bytes().all(|b| b.is_ascii_digit()) {
        format!("{}-{}-{} {}:{}:{}", &value[0..4], &value[4..6], &value[6..8], &value[8..10], &value[10..12], &value[12..14])
    } else {
        value.to_owned()
    }
}

/// Parses Tencent's `v_sh600519="1~name~...";` records. Missing optional
/// numeric fields become zero; a record without a current price is ignored.
pub fn parse_quotes(response: &str) -> HashMap<String, Quote> {
    let mut quotes = HashMap::new();
    for line in response.lines() {
        let line = line.trim();
        let Some((head, rest)) = line.split_once("=\"") else { continue };
        let Some(code) = head.strip_prefix("v_") else { continue };
        let Some(data) = rest.strip_suffix("\";") else { continue };
        let values: Vec<&str> = data.split('~').collect();
        let now = values.get(3).and_then(|v| v.parse::<f64>().ok()).filter(|n| n.is_finite());
        let Some(now) = now else { continue };
        let quote = Quote {
            code: code.to_ascii_lowercase(),
            name: values.get(1).unwrap_or(&"").trim().to_owned(),
            now,
            change: number(&values, 31),
            change_percent: number(&values, 32),
            high: number(&values, 33),
            low: number(&values, 34),
            turnover_rate: number(&values, 38),
            volume_ratio: number(&values, 49),
            average_price: number(&values, 51),
            time: format_quote_time(values.get(30).unwrap_or(&"")),
        };
        quotes.insert(quote.code.clone(), quote);
    }
    quotes
}

pub fn fetch_quotes(stocks: &[Stock]) -> Result<HashMap<String, Quote>, Error> {
    if stocks.is_empty() {
        return Ok(HashMap::new());
    }
    let mut codes: Vec<String> = stocks.iter().map(|s| s.code.clone()).collect();
    codes.sort();
    codes.dedup();
    fetch_quote_codes(&codes)
}

fn fetch_quote_codes(codes: &[String]) -> Result<HashMap<String, Quote>, Error> {
    if codes.is_empty() {
        return Ok(HashMap::new());
    }
    let mut request = HttpRequest::get(&format!("{QUOTES_URL}{}", codes.join(",")))
        .header("Referer", "https://gu.qq.com/");
    request.timeout_ms = Some(4_000);
    let response = host::fetch(&request)?;
    if response.status != 200 {
        return Err(Error::Failed(format!("行情服务返回 HTTP {}", response.status)));
    }
    // Tencent quotes are GBK, not UTF-8. Decoding the bytes here preserves
    // Chinese stock names instead of replacing them with U+FFFD.
    let (text, _, _) = GBK.decode(&response.body);
    Ok(parse_quotes(&text))
}

fn fetch_market_quotes() -> Result<Vec<MarketQuote>, Error> {
    let codes: Vec<String> = MARKET_INDICES.iter().map(|(code, _, _)| (*code).to_owned()).collect();
    let quotes = fetch_quote_codes(&codes)?;
    Ok(MARKET_INDICES.iter().map(|(code, name, market)| {
        let normalized = code.to_ascii_lowercase();
        let mut result = MarketQuote {
            code: normalized.clone(),
            name: (*name).to_owned(),
            market: (*market).to_owned(),
            ..MarketQuote::default()
        };
        if let Some(quote) = quotes.get(&normalized) {
            result.available = true;
            result.current_price = quote.now;
            result.change = quote.change;
            result.change_percent = quote.change_percent;
            result.high = quote.high;
            result.low = quote.low;
            result.updated_at = quote.time.clone();
        }
        result
    }).collect())
}

fn parse_five_day(response: &str, code: &str) -> Result<Vec<KlinePoint>, Error> {
    let root: Value = serde_json::from_str(response).map_err(|_| invalid("5 日图服务返回了无法识别的数据"))?;
    if root.get("code").and_then(Value::as_i64).unwrap_or(-1) != 0 {
        return Err(Error::Failed("5 日图服务返回错误".into()));
    }
    let stock_data = root.get("data").and_then(|data| data.get(code)).ok_or_else(|| invalid("未获取到 5 日图数据"))?;
    let days = stock_data.get("data").and_then(Value::as_array).filter(|days| !days.is_empty())
        .ok_or_else(|| invalid("未获取到 5 日图数据"))?;
    let mut sessions: Vec<Vec<KlinePoint>> = Vec::new();
    // The service returns sessions newest first. Keep the latest five sessions
    // that contain prices, then emit them oldest -> newest for the chart.
    for day in days {
        let Some(date) = day.get("date").and_then(Value::as_str) else { continue };
        if date.len() != 8 || !date.bytes().all(|byte| byte.is_ascii_digit()) {
            continue;
        }
        let Some(records) = day.get("data").and_then(Value::as_array) else { continue };
        let mut points = Vec::new();
        // The third field is cumulative session volume, so convert it to a
        // per-minute delta for the generic point representation.
        let mut previous_volume = 0.0;
        for record in records {
            let Some(values) = record.as_str() else { continue };
            let mut fields = values.split_whitespace();
            let (Some(time), Some(price_text)) = (fields.next(), fields.next()) else { continue };
            if time.len() != 4 || !time.bytes().all(|byte| byte.is_ascii_digit()) {
                continue;
            }
            let Ok(price) = price_text.parse::<f64>() else { continue };
            if !price.is_finite() || price <= 0.0 {
                continue;
            }
            let cumulative_volume = fields.next().and_then(|value| value.parse::<f64>().ok())
                .filter(|volume| volume.is_finite() && *volume >= 0.0)
                .unwrap_or(previous_volume);
            let volume = (cumulative_volume - previous_volume).max(0.0);
            previous_volume = cumulative_volume;
            points.push(KlinePoint {
                date: format_kline_date(&format!("{date}{time}"), true),
                open: price,
                close: price,
                high: price,
                low: price,
                volume,
            });
        }
        if !points.is_empty() {
            sessions.push(points);
            if sessions.len() == FIVE_DAY_SESSIONS {
                break;
            }
        }
    }
    sessions.reverse();
    let points: Vec<KlinePoint> = sessions.into_iter().flatten().collect();
    if points.is_empty() {
        return Err(invalid("未获取到 5 日图数据"));
    }
    Ok(points)
}

fn format_kline_date(value: &str, minute: bool) -> String {
    if minute && value.len() == 12 && value.bytes().all(|b| b.is_ascii_digit()) {
        format!("{}-{}-{} {}:{}", &value[0..4], &value[4..6], &value[6..8], &value[8..10], &value[10..12])
    } else {
        value.to_owned()
    }
}

fn parse_kline(response: &str, code: &str, period: KlinePeriod) -> Result<Vec<KlinePoint>, Error> {
    let root: Value = serde_json::from_str(response).map_err(|_| invalid("K 线服务返回了无法识别的数据"))?;
    if root.get("code").and_then(Value::as_i64).unwrap_or(-1) != 0 {
        return Err(Error::Failed("K 线服务返回错误".into()));
    }
    let stock_data = root.get("data").and_then(|data| data.get(code)).ok_or_else(|| invalid("未获取到 K 线数据"))?;
    let records = period.record_keys().into_iter().find_map(|key| stock_data.get(*key).and_then(Value::as_array).filter(|records| !records.is_empty()))
        .ok_or_else(|| invalid("未获取到 K 线数据"))?;
    let start = records.len().saturating_sub(period.fetch_count());
    let mut points = Vec::new();
    for record in &records[start..] {
        let Some(values) = record.as_array() else { continue };
        let Some(date) = values.first().and_then(Value::as_str).filter(|date| date.len() <= 16) else { continue };
        let parse = |index: usize| values.get(index).and_then(Value::as_str).and_then(|value| value.parse::<f64>().ok()).filter(|n| n.is_finite());
        let (Some(open), Some(close), Some(high), Some(low)) = (parse(1), parse(2), parse(3), parse(4)) else { continue };
        if open <= 0.0 || close <= 0.0 || high <= 0.0 || low <= 0.0 || high < low {
            continue;
        }
        points.push(KlinePoint {
            date: format_kline_date(date, period == KlinePeriod::Minute),
            open,
            close,
            high: high.max(open).max(close),
            low: low.min(open).min(close),
            volume: parse(5).unwrap_or(0.0).max(0.0),
        });
    }
    if points.is_empty() {
        return Err(invalid("未获取到 K 线数据"));
    }
    Ok(points)
}

fn fetch_kline(code: &str, period: KlinePeriod) -> Result<Vec<KlinePoint>, Error> {
    // Tencent's minute endpoint currently rejects Hong Kong stock codes.
    if period == KlinePeriod::Minute && code.starts_with("hk") {
        return Err(invalid("分钟 K 线暂不支持港股"));
    }
    let url = match period {
        KlinePeriod::Minute => format!("{MINUTE_KLINE_URL}{code},m1,,{}", period.fetch_count()),
        KlinePeriod::FiveDay => format!("{FIVE_DAY_URL}{code}"),
        _ => format!("{KLINE_URL}{code},{},,,{},qfq", period.as_str(), period.fetch_count()),
    };
    let mut request = HttpRequest::get(&url).header("Referer", "https://gu.qq.com/");
    request.timeout_ms = Some(6_000);
    let response = host::fetch(&request)?;
    let service = if period == KlinePeriod::FiveDay { "5 日图服务" } else { "K 线服务" };
    if response.status != 200 {
        return Err(Error::Failed(format!("{service}返回 HTTP {}", response.status)));
    }
    let text = String::from_utf8(response.body).map_err(|_| invalid(format!("{service}返回了无法识别的数据")))?;
    if period == KlinePeriod::FiveDay {
        parse_five_day(&text, code)
    } else {
        parse_kline(&text, code, period)
    }
}

fn alert_for(stock: &Stock) -> Option<(String, String)> {
    if !stock.alerts_enabled || stock.current_price <= 0.0 {
        return None;
    }
    let mut keys = Vec::new();
    let mut messages = Vec::new();
    if stock.alert_price > 0.0 && stock.current_price > stock.alert_price {
        keys.push("sell");
        messages.push(format!("现价 {:.2} 高于卖出提醒价 {:.2}", stock.current_price, stock.alert_price));
    }
    if stock.alert_price < 0.0 && stock.current_price < stock.alert_price.abs() {
        keys.push("sell-alert-buy");
        messages.push(format!("现价 {:.2} 低于买入提醒价 {:.2}", stock.current_price, stock.alert_price.abs()));
    }
    if stock.buy_alert_price > 0.0 && stock.current_price < stock.buy_alert_price {
        keys.push("buy");
        messages.push(format!("现价 {:.2} 低于买入提醒价 {:.2}", stock.current_price, stock.buy_alert_price));
    }
    (!messages.is_empty()).then(|| (keys.join("+"), messages.join("；")))
}

/// Fetches and persists one refresh. The returned warning lists codes absent
/// from the response; successfully returned quotes are still applied.
pub fn refresh_data(allow_notifications: bool) -> Result<Option<String>, Error> {
    let mut stocks = load_stocks()?;
    let settings = load_settings()?;
    let wechat = if WECHAT_FEATURE_ENABLED { load_wechat()? } else { WechatConfig::default() };
    if stocks.is_empty() {
        return Ok(None);
    }
    let quotes = fetch_quotes(&stocks)?;
    let mut missing = Vec::new();
    let mut wechat_messages = Vec::new();

    for stock in &mut stocks {
        let Some(quote) = quotes.get(&stock.code) else {
            missing.push(stock.code.clone());
            continue;
        };
        stock.current_price = quote.now;
        if !quote.name.is_empty() {
            stock.name = quote.name.clone();
        }
        stock.change = quote.change;
        stock.change_percent = quote.change_percent;
        stock.high = quote.high;
        stock.low = quote.low;
        stock.turnover_rate = quote.turnover_rate;
        stock.volume_ratio = quote.volume_ratio;
        stock.average_price = quote.average_price;
        stock.updated_at = quote.time.clone();

        let alert = settings.notifications.then(|| alert_for(stock)).flatten();
        match alert {
            Some((key, message)) if stock.active_alert != key => {
                let title = if stock.name.is_empty() { stock.code.clone() } else { format!("{} {}", stock.name, stock.code) };
                if allow_notifications {
                    let title = display_text(&format!("股价提醒：{title}"), &settings.language);
                    let message = display_text(&message, &settings.language);
                    host::notify(NotificationLevel::Warning, &title, &message);
                }
                if allow_notifications && wechat.enabled {
                    wechat_messages.push(wechat_data(stock, &key, &message, &settings.language));
                }
                stock.active_alert = key;
            }
            Some((key, _)) => stock.active_alert = key,
            None => stock.active_alert.clear(),
        }
    }
    save_stocks(&stocks)?;
    let mut warnings = Vec::new();
    if !missing.is_empty() {
        warnings.push(format!("未获取到 {} 的行情", missing.join(", ")));
    }
    if let Err(error) = send_wechat_messages(&wechat, &wechat_messages) {
        let detail = display_text(&error.to_string(), &settings.language);
        host::log(LogLevel::Warn, &format!("stock-record wechat send failed: {detail}"));
        warnings.push(format!("微信提醒发送失败：{error}"));
    }
    Ok((!warnings.is_empty()).then(|| display_text(&warnings.join("；"), &settings.language)))
}

fn post(message: &Value) -> Result<(), Error> {
    host::post_view_message(VIEW, &message.to_string())
}

fn post_state(error: Option<String>, message: Option<String>) -> Result<(), Error> {
    post_state_with_action(error, message, None)
}

fn post_state_with_action(error: Option<String>, message: Option<String>, action: Option<&str>) -> Result<(), Error> {
    post_state_snapshot(error, message, action, None)
}

fn post_state_snapshot(
    error: Option<String>,
    message: Option<String>,
    action: Option<&str>,
    markets: Option<Vec<MarketQuote>>,
) -> Result<(), Error> {
    let settings = load_settings()?;
    let language = settings.language.clone();
    let wechat = if WECHAT_FEATURE_ENABLED { load_wechat()? } else { WechatConfig::default() };
    let mut stocks = load_stocks()?;
    let mut markets = markets;
    if language == "pinyin" {
        for stock in &mut stocks {
            stock.name = pinyin_text(&stock.name);
        }
        if let Some(indices) = &mut markets {
            for index in indices {
                index.name = pinyin_text(&index.name);
            }
        }
    }
    post(&json!({
        "op": "state",
        "stocks": stocks,
        "markets": markets,
        "settings": settings,
        "wechat": wechat_public(&wechat),
        "error": error.map(|text| display_text(&text, &language)),
        "message": message.map(|text| display_text(&text, &language)),
        "action": action,
        "receivedAt": now_secs(),
    }))
}

fn refresh_view_data(allow_notifications: bool) -> Result<Option<String>, Error> {
    // Refresh stocks and indices independently so one unavailable service does
    // not discard successful updates from the other.
    let stock_result = refresh_data(allow_notifications);
    let market_result = fetch_market_quotes();
    let mut errors = Vec::new();
    let warning = match stock_result {
        Ok(warning) => warning,
        Err(error) => {
            errors.push(error.to_string());
            None
        }
    };
    let markets = match market_result {
        Ok(markets) => Some(markets),
        Err(error) => {
            errors.push(error.to_string());
            None
        }
    };
    let error = (!errors.is_empty()).then(|| errors.join("；"));
    let message = if error.is_some() { warning.clone() } else { Some(warning.clone().unwrap_or_else(|| "行情已刷新".into())) };
    post_state_snapshot(error.clone(), message, Some("refresh"), markets)?;
    if let Some(error) = error {
        Err(Error::Failed(error))
    } else {
        Ok(warning)
    }
}

fn post_error_for(operation: Option<&str>, error: Error) {
    let language = load_settings().map(|settings| settings.language).unwrap_or_else(|_| "en".into());
    let message = display_text(&error.to_string(), &language);
    let log_message = operation.map(|op| format!("op={op} failed: {message}")).unwrap_or_else(|| message.clone());
    host::log(LogLevel::Warn, &format!("stock-record {log_message}"));
    let _ = post(&json!({ "op": "error", "error": message, "action": operation }));
}

impl StockRecord {
    fn handle_message(&mut self, text: &str) -> Result<(), Error> {
        let value: Value = serde_json::from_str(text).map_err(json_error)?;
        match value.get("op").and_then(Value::as_str) {
            Some("init") => post_state(None, None),
            Some("save") => {
                let stock: Stock = serde_json::from_value(value.get("stock").cloned().ok_or_else(|| invalid("缺少股票数据"))?).map_err(json_error)?;
                operation_log("save stage=load_settings");
                let language = load_settings()?.language;
                operation_log("save stage=load_stocks");
                let mut stocks = load_stocks()?;
                let mut stock = stock;
                if language == "pinyin" {
                    if let Some(existing) = stocks.iter().find(|existing| existing.id == stock.id) {
                        if stock.name == pinyin_text(&existing.name) {
                            stock.name = existing.name.clone();
                        }
                    }
                }
                operation_log(&format!("save stage=upsert existing={} records={}", !stock.id.is_empty(), stocks.len()));
                upsert(&mut stocks, stock)?;
                operation_log("save stage=write_storage");
                save_stocks(&stocks)?;
                operation_log("save stage=post_state storage=ok");
                post_state_with_action(None, Some("保存成功，点击刷新获取最新行情".into()), Some("save"))
            }
            Some("delete") => {
                let id = value.get("id").and_then(Value::as_str).ok_or_else(|| invalid("缺少记录 ID"))?;
                let mut stocks = load_stocks()?;
                let before = stocks.len();
                stocks.retain(|stock| stock.id != id);
                if stocks.len() == before {
                    return Err(invalid("要删除的记录不存在"));
                }
                save_stocks(&stocks)?;
                post_state_with_action(None, Some("删除成功".into()), Some("delete"))
            }
            Some("settings") => {
                let settings: Settings = serde_json::from_value(value.get("settings").cloned().ok_or_else(|| invalid("缺少设置"))?).map_err(json_error)?;
                save_settings(&settings)?;
                if value.get("quiet").and_then(Value::as_bool).unwrap_or(false) {
                    Ok(())
                } else {
                    post_state_with_action(None, Some("设置已保存".into()), Some("settings"))
                }
            }
            Some("wechat-settings") => {
                operation_log("wechat-config stage=validate");
                let config = wechat_input(&value)?;
                validate_wechat(&config, config.enabled)?;
                save_wechat(&config)?;
                operation_log("wechat-config stage=complete storage=ok");
                post_state_with_action(None, Some("微信配置已保存".into()), Some("wechat-settings"))
            }
            Some("wechat-test") => {
                let config = wechat_input(&value)?;
                send_wechat_test(&config)?;
                post_state_with_action(None, Some("微信测试消息已发送".into()), Some("wechat-test"))
            }
            Some("refresh") => match refresh_view_data(true) {
                Ok(_) => Ok(()),
                Err(_) => Ok(()), // The partial result and error are already in the state message.
            },
            Some("kline") => {
                let request_id = value.get("requestId").and_then(Value::as_u64).ok_or_else(|| invalid("缺少 K 线请求 ID"))?;
                let code = normalize_code(value.get("code").and_then(Value::as_str).ok_or_else(|| invalid("缺少股票数据"))?)?;
                let period = KlinePeriod::parse(value.get("period").and_then(Value::as_str).unwrap_or("day"))?;
                match fetch_kline(&code, period) {
                    Ok(points) => post(&json!({ "op": "kline", "requestId": request_id, "code": code, "period": period.as_str(), "points": points })),
                    Err(error) => {
                        operation_log("kline request failed");
                        let language = load_settings().map(|settings| settings.language).unwrap_or_else(|_| "en".into());
                        let message = display_text(&error.to_string(), &language);
                        post(&json!({ "op": "kline", "requestId": request_id, "code": code, "period": period.as_str(), "points": [], "error": message }))
                    }
                }
            }
            Some("client-log") => {
                let event = value.get("event").and_then(Value::as_str).ok_or_else(|| invalid("缺少页面日志事件"))?;
                if event.len() > 120 || !event.bytes().all(|b| b.is_ascii_graphic() || b == b' ') {
                    return Err(invalid("页面日志事件格式不正确"));
                }
                operation_log(&format!("page event={event}"));
                Ok(())
            }
            Some(other) => Err(invalid(format!("未知页面操作：{other}"))),
            None => Err(invalid("页面消息缺少 op")),
        }
    }
}

impl Plugin for StockRecord {
    fn run_command(&mut self, id: &str, _ctx: &Invocation, _arg: Option<&str>) -> Result<Option<String>, Error> {
        match id {
            "open" => {
                host::reveal_view(VIEW)?;
                let _ = post_state(None, None);
                Ok(None)
            }
            "refresh" => {
                host::reveal_view(VIEW)?;
                refresh_view_data(true)
            }
            _ => Err(Error::NotFound(format!("command {id}"))),
        }
    }
}

impl Views for StockRecord {
    fn render(&mut self, view: &str, _viewport: Option<Viewport>, _ctx: &Invocation) -> Result<View, Error> {
        if view != VIEW {
            return Err(Error::NotFound(view.into()));
        }
        // Never call refresh_view for ordinary updates: doing so reloads this
        // page. State is sent through post_view_message instead.
        Ok(View::new(Body::Html(PAGE.into())))
    }

    fn handle(&mut self, view: &str, event: ViewEvent, _ctx: &Invocation) -> Result<(), Error> {
        if view != VIEW {
            return Err(Error::NotFound(view.into()));
        }
        if let ViewEvent::Message(text) = event {
            let operation = serde_json::from_str::<Value>(&text)
                .ok()
                .and_then(|value| value.get("op").and_then(Value::as_str).map(str::to_owned))
                .unwrap_or_else(|| "invalid_json".into());
            operation_log(&format!("view request start op={operation}"));
            if let Err(error) = self.handle_message(&text) {
                post_error_for(Some(&operation), error);
            } else {
                operation_log(&format!("view request complete op={operation}"));
            }
        }
        Ok(())
    }
}

register_plugin!(StockRecord, views);

#[cfg(test)]
mod tests {
    use super::*;
    use openidea_plugin::HttpResponse;
    use openidea_plugin::mock::MockHost;

    fn quote_sample(code: &str, name: &str, now: &str) -> String {
        let mut values = vec![""; 52];
        values[0] = "1";
        values[1] = name;
        values[2] = "";
        values[3] = now;
        values[30] = "20261127161454";
        values[31] = "3.36";
        values[32] = "0.23";
        values[33] = "1481.41";
        values[34] = "1452.99";
        values[38] = "0.32";
        values[49] = "0.81";
        values[51] = "1469.32";
        format!("v_{code}=\"{}\";\r\n", values.join("~"))
    }

    fn sample(now: &str) -> String {
        quote_sample("sh600519", "贵州茅台", now)
    }

    fn kline_sample() -> String {
        json!({
            "code": 0,
            "data": {
                "sh600519": {
                    "qfqday": [
                        ["2026-11-27", "1460.00", "1472.36", "1481.41", "1452.99", "39828.00"],
                        ["2026-11-28", "1472.00", "1468.00", "1480.00", "1460.00", "32000.00"]
                    ]
                }
            }
        }).to_string()
    }

    fn stock() -> Stock {
        Stock {
            id: "s1".into(),
            code: "sh600519".into(),
            name: "茅台".into(),
            buy_price: 1400.0,
            shares: 100.0,
            alert_price: 1470.0,
            alerts_enabled: true,
            holding: true,
            ..Stock::default()
        }
    }

    fn wechat_config() -> WechatConfig {
        WechatConfig {
            enabled: true,
            app_id: "wx1234567890abcdef".into(),
            app_secret: "private_test_secret".into(),
            open_id: "openid_test_user".into(),
            template_id: "template_test_id".into(),
        }
    }

    #[test]
    fn normalizes_supported_codes() {
        assert_eq!(normalize_code(" 600519 ").unwrap(), "sh600519");
        assert_eq!(normalize_code("000001").unwrap(), "sz000001");
        assert_eq!(normalize_code("920001").unwrap(), "bj920001");
        assert_eq!(normalize_code("900901").unwrap(), "sh900901");
        assert_eq!(normalize_code("HK00700").unwrap(), "hk00700");
        assert!(normalize_code("").is_err());
        assert!(normalize_code("s").is_err());
        assert!(normalize_code("茅台").is_err());
        assert!(normalize_code("600519,1400").is_err());
        assert!(normalize_code("sh600519&x=1").is_err());
    }

    #[test]
    fn parses_tencent_fields_without_panicking_on_bad_rows() {
        let quotes = parse_quotes(&format!("garbage\nv_bad=\"x~y\";\n{}", sample("1472.36")));
        let quote = &quotes["sh600519"];
        assert_eq!(quote.name, "贵州茅台");
        assert_eq!(quote.now, 1472.36);
        assert_eq!(quote.change, 3.36);
        assert_eq!(quote.change_percent, 0.23);
        assert_eq!(quote.high, 1481.41);
        assert_eq!(quote.low, 1452.99);
        assert_eq!(quote.turnover_rate, 0.32);
        assert_eq!(quote.volume_ratio, 0.81);
        assert_eq!(quote.average_price, 1469.32);
        assert_eq!(quote.time, "2026-11-27 16:14:54");
        assert_eq!(quotes.len(), 1);
    }

    #[test]
    fn parses_daily_weekly_and_monthly_kline_points() {
        let points = parse_kline(&kline_sample(), "sh600519", KlinePeriod::Day).unwrap();
        assert_eq!(points.len(), 2);
        assert_eq!(points[0].date, "2026-11-27");
        assert_eq!(points[0].open, 1460.0);
        assert_eq!(points[0].close, 1472.36);
        assert_eq!(points[0].high, 1481.41);
        assert_eq!(points[0].low, 1452.99);
        assert_eq!(points[0].volume, 39828.0);
        let fallback = kline_sample().replace("qfqday", "day");
        assert_eq!(parse_kline(&fallback, "sh600519", KlinePeriod::Day).unwrap().len(), 2);
        let weekly = kline_sample().replace("qfqday", "qfqweek");
        assert_eq!(parse_kline(&weekly, "sh600519", KlinePeriod::Week).unwrap().len(), 2);
        let monthly = kline_sample().replace("qfqday", "qfqmonth");
        assert_eq!(parse_kline(&monthly, "sh600519", KlinePeriod::Month).unwrap().len(), 2);
        assert!(parse_kline(r#"{"code":0,"data":{}}"#, "sh600519", KlinePeriod::Day).is_err());
        assert!(parse_kline(r#"{"code":1,"data":{}}"#, "sh600519", KlinePeriod::Day).is_err());
        assert!(KlinePeriod::parse("year").is_err());
    }

    #[test]
    fn parses_five_day_minute_prices_in_chronological_order() {
        let response = json!({
            "code": 0,
            "data": { "sh600519": { "data": [
                { "date": "20261203", "prec": "1481.78", "data": [
                    "0930 1477.02 163 24075426.00",
                    "0931 1478.42 836 123563827.02"
                ] },
                { "date": "20261202", "prec": "1481.06", "data": [
                    "0930 1470.58 333 48970314.00",
                    "1530 1481.78 39844 5899879818.16"
                ] }
            ] } }
        }).to_string();
        let points = parse_five_day(&response, "sh600519").unwrap();
        assert_eq!(points.len(), 4);
        assert_eq!(points[0].date, "2026-12-02 09:30");
        assert_eq!(points[1].date, "2026-12-02 15:30");
        assert_eq!(points[2].date, "2026-12-03 09:30");
        assert_eq!(points[3].date, "2026-12-03 09:31");
        assert_eq!(points[0].close, 1470.58);
        assert_eq!(points[3].open, 1478.42);
        assert_eq!(points[3].high, 1478.42);
        assert_eq!(points[3].low, 1478.42);
        assert_eq!(points[2].volume, 163.0);
        assert_eq!(points[3].volume, 673.0);
        assert_eq!(points[1].volume, 39511.0);
        assert!(parse_five_day(r#"{"code":0,"data":{}}"#, "sh600519").is_err());
    }

    #[test]
    fn five_day_trend_skips_empty_sessions_and_caps_at_five() {
        let mut days = vec![json!({ "date": "20261204", "data": [] })];
        for day in (1..=6).rev() {
            days.push(json!({
                "date": format!("202611{day:02}"),
                "data": [format!("0930 10.{day:02} 1 10")]
            }));
        }
        let response = json!({ "code": 0, "data": { "sh600519": { "data": days } } }).to_string();
        let points = parse_five_day(&response, "sh600519").unwrap();
        assert_eq!(points.len(), 5);
        assert_eq!(points[0].date, "2026-11-02 09:30");
        assert_eq!(points[4].date, "2026-11-06 09:30");
    }

    #[test]
    fn parses_and_formats_one_minute_candles() {
        let response = json!({
            "code": 0,
            "data": { "sh600519": { "m1": [["202612031100", "1481.96", "1480.87", "1481.98", "1480.65", "45.00"]] } }
        }).to_string();
        let points = parse_kline(&response, "sh600519", KlinePeriod::Minute).unwrap();
        assert_eq!(points[0].date, "2026-12-03 11:00");
        assert_eq!(points[0].open, 1481.96);
        assert_eq!(points[0].close, 1480.87);
        assert_eq!(points[0].volume, 45.0);
        assert!(fetch_kline("hk00700", KlinePeriod::Minute).is_err());
    }

    #[test]
    fn returns_all_market_slots_and_marks_missing_quotes_unavailable() {
        let host = MockHost::install().with_capabilities(&["net:qt.gtimg.cn"]);
        host.on_fetch(|request| {
            assert!(request.url.contains("sh000001"));
            assert!(request.url.contains("hkHSI"));
            let text = format!("{}{}", quote_sample("sh000001", "上证指数", "3667.76"), quote_sample("hkHSI", "恒生指数", "22663.35"));
            let (body, _, _) = GBK.encode(&text);
            Ok(HttpResponse { status: 200, headers: vec![], body: body.into_owned() })
        });
        let markets = fetch_market_quotes().unwrap();
        assert_eq!(markets.len(), MARKET_INDICES.len());
        assert!(markets[0].available);
        assert_eq!(markets[0].current_price, 3667.76);
        assert!(markets.iter().find(|quote| quote.code == "hkhsi").unwrap().available);
        assert!(!markets.iter().find(|quote| quote.code == "sz399001").unwrap().available);
    }

    #[test]
    fn kline_view_request_returns_validated_points_with_matching_id() {
        let host = MockHost::install().with_capabilities(&["net:web.ifzq.gtimg.cn"]);
        host.on_fetch(|request| {
            assert_eq!(request.url, "https://web.ifzq.gtimg.cn/appstock/app/fqkline/get?param=sh600519,day,,,120,qfq");
            Ok(HttpResponse { status: 200, headers: vec![], body: kline_sample().into_bytes() })
        });
        let message = json!({ "op": "kline", "code": "600519", "requestId": 42 });
        let mut plugin = StockRecord;
        plugin.handle(VIEW, ViewEvent::Message(message.to_string()), &host.invocation()).unwrap();
        let reply: Value = serde_json::from_str(&host.view_messages().pop().unwrap().1).unwrap();
        assert_eq!(reply["op"], "kline");
        assert_eq!(reply["requestId"], 42);
        assert_eq!(reply["code"], "sh600519");
        assert_eq!(reply["points"].as_array().unwrap().len(), 2);
        assert_eq!(reply["points"][0]["close"], 1472.36);
    }

    #[test]
    fn kline_view_supports_minute_and_five_day_requests() {
        let host = MockHost::install().with_capabilities(&["storage", "net:ifzq.gtimg.cn", "net:web.ifzq.gtimg.cn"]);
        host.on_fetch(|request| {
            if request.url.starts_with(MINUTE_KLINE_URL) {
                assert_eq!(request.url, "https://ifzq.gtimg.cn/appstock/app/kline/mkline?param=sh600519,m1,,120");
                return Ok(HttpResponse {
                    status: 200,
                    headers: vec![],
                    body: json!({ "code": 0, "data": { "sh600519": { "m1": [["202612031100", "1481.96", "1480.87", "1481.98", "1480.65", "45.00"]] } } }).to_string().into_bytes(),
                });
            }
            if request.url.starts_with(FIVE_DAY_URL) {
                assert_eq!(request.url, "https://web.ifzq.gtimg.cn/appstock/app/day/query?code=sh600519");
                return Ok(HttpResponse {
                    status: 200,
                    headers: vec![],
                    body: json!({ "code": 0, "data": { "sh600519": { "data": [
                        { "date": "20261203", "data": ["0930 1477.02 163 24075426.00", "0931 1478.42 836 123563827.02"] }
                    ] } } }).to_string().into_bytes(),
                });
            }
            panic!("unexpected chart URL: {}", request.url);
        });
        let mut plugin = StockRecord;
        let minute = json!({ "op": "kline", "code": "600519", "requestId": 43, "period": "m1" });
        plugin.handle(VIEW, ViewEvent::Message(minute.to_string()), &host.invocation()).unwrap();
        let reply: Value = serde_json::from_str(&host.view_messages().pop().unwrap().1).unwrap();
        assert_eq!(reply["period"], "m1");
        assert_eq!(reply["points"][0]["date"], "2026-12-03 11:00");

        let five_day = json!({ "op": "kline", "code": "600519", "requestId": 44, "period": "5day" });
        plugin.handle(VIEW, ViewEvent::Message(five_day.to_string()), &host.invocation()).unwrap();
        let reply: Value = serde_json::from_str(&host.view_messages().pop().unwrap().1).unwrap();
        assert_eq!(reply["period"], "5day");
        assert_eq!(reply["points"].as_array().unwrap().len(), 2);
        assert_eq!(reply["points"][0]["date"], "2026-12-03 09:30");
        assert_eq!(reply["points"][0]["close"], 1477.02);
        assert_eq!(reply["points"][1]["date"], "2026-12-03 09:31");
        assert_eq!(reply["points"][1]["close"], 1478.42);
        assert_eq!(reply["points"][1]["volume"], 673.0);
    }

    #[test]
    fn empty_watchlist_does_not_block_market_refresh() {
        let _host = MockHost::install().with_capabilities(&["storage"]);
        assert_eq!(refresh_data(false).unwrap(), None);
    }

    #[test]
    fn refresh_view_returns_market_indices_without_stock_records() {
        let host = MockHost::install().with_capabilities(&["storage", "net:qt.gtimg.cn"]);
        host.on_fetch(|_| {
            let text = quote_sample("sh000001", "上证指数", "3667.76");
            let (body, _, _) = GBK.encode(&text);
            Ok(HttpResponse { status: 200, headers: vec![], body: body.into_owned() })
        });
        let mut plugin = StockRecord;
        let message = json!({ "op": "refresh" });
        plugin.handle(VIEW, ViewEvent::Message(message.to_string()), &host.invocation()).unwrap();
        let reply: Value = serde_json::from_str(&host.view_messages().pop().unwrap().1).unwrap();
        assert_eq!(reply["op"], "state");
        assert_eq!(reply["action"], "refresh");
        assert_eq!(reply["error"], Value::Null);
        assert_eq!(reply["stocks"].as_array().unwrap().len(), 0);
        assert_eq!(reply["markets"].as_array().unwrap().len(), MARKET_INDICES.len());
        assert_eq!(reply["markets"][0]["available"], true);
        assert_eq!(reply["markets"][0]["currentPrice"], 3667.76);
    }

    #[test]
    fn validates_and_upserts_records() {
        let mut stocks = Vec::new();
        let mut added = stock();
        added.id.clear();
        added.code = "600519".into();
        upsert(&mut stocks, added).unwrap();
        assert_eq!(stocks[0].code, "sh600519");
        assert!(!stocks[0].id.is_empty());
        let mut duplicate = stock();
        duplicate.id = "s2".into();
        assert!(upsert(&mut stocks, duplicate).is_err());
        let mut invalid = stock();
        invalid.id = "s2".into();
        invalid.code = "sz000001".into();
        invalid.buy_price = -1.0;
        assert!(upsert(&mut stocks, invalid).is_err());
    }

    #[test]
    fn saves_from_the_view_and_keeps_data_in_storage() {
        let host = MockHost::install().with_capabilities(&["storage"]);
        let mut plugin = StockRecord;
        let view = plugin.render(VIEW, None, &host.invocation()).unwrap();
        assert!(matches!(view.body, Body::Html(_)));
        let message = json!({ "op": "save", "stock": { "code": "600519", "name": "茅台", "alertsEnabled": true } });
        plugin.handle(VIEW, ViewEvent::Message(message.to_string()), &host.invocation()).unwrap();
        let stocks = load_stocks().unwrap();
        assert_eq!(stocks.len(), 1);
        assert_eq!(stocks[0].code, "sh600519");
        assert!(stocks[0].alerts_enabled);
        let reply: Value = serde_json::from_str(&host.view_messages().pop().unwrap().1).unwrap();
        assert_eq!(reply["op"], "state");
        assert_eq!(reply["action"], "save");
        assert_eq!(reply["stocks"][0]["code"], "sh600519");
    }

    #[test]
    fn table_layout_settings_are_validated_and_saved_quietly() {
        let host = MockHost::install().with_capabilities(&["storage"]);
        let message = json!({
            "op": "settings",
            "quiet": true,
            "settings": {
                "autoRefresh": true,
                "notifications": true,
                "language": "pinyin",
                "columnWidths": { "name": 500, "currentPrice": 20, "unknown": 300 },
                "sortKey": "profit",
                "sortDirection": "desc"
            }
        });
        let mut plugin = StockRecord;
        plugin.handle(VIEW, ViewEvent::Message(message.to_string()), &host.invocation()).unwrap();
        assert!(host.view_messages().is_empty());
        let settings = load_settings().unwrap();
        assert_eq!(settings.column_widths.get("name"), Some(&500));
        assert!(!settings.column_widths.contains_key("currentPrice"));
        assert!(!settings.column_widths.contains_key("unknown"));
        assert_eq!(settings.language, "pinyin");
        assert_eq!(settings.sort_key, "profit");
        assert_eq!(settings.sort_direction, "desc");
    }

    #[test]
    fn page_diagnostics_do_not_create_a_response_loop() {
        let host = MockHost::install().with_capabilities(&["storage"]);
        let message = json!({ "op": "client-log", "event": "save-submit" });
        let mut plugin = StockRecord;
        plugin.handle(VIEW, ViewEvent::Message(message.to_string()), &host.invocation()).unwrap();
        assert!(host.view_messages().is_empty());
    }

    #[test]
    fn english_messages_preserve_chinese_stock_names() {
        let source = "股价提醒：贵州茅台 sh600519";
        assert_eq!(display_text(source, "en"), "Price alert: 贵州茅台 sh600519");
        assert_eq!(display_text(source, "zh-CN"), source);
        assert_eq!(display_text("请先添加股票", "en"), "Add a stock first.");
        assert_eq!(
            display_text("现价 1472.36 高于卖出提醒价 1470.00", "en"),
            "Current price 1472.36 is above the sell alert price 1470.00."
        );
    }

    #[test]
    fn english_state_translates_messages_but_never_rewrites_names() {
        let host = MockHost::install().with_capabilities(&["storage"]);
        save_stocks(&[stock()]).unwrap();
        save_settings(&Settings { language: "en".into(), ..Settings::default() }).unwrap();
        post_state(None, Some("保存成功，点击刷新获取最新行情".into())).unwrap();
        let reply: Value = serde_json::from_str(&host.view_messages().pop().unwrap().1).unwrap();
        assert_eq!(reply["settings"]["language"], "en");
        assert_eq!(reply["stocks"][0]["name"], "茅台");
        assert_eq!(reply["message"], "Saved. Refresh quotes to fetch the latest data.");
        assert_eq!(load_stocks().unwrap()[0].name, "茅台");
    }

    #[test]
    fn chinese_state_keeps_chinese_messages_and_names() {
        let host = MockHost::install().with_capabilities(&["storage"]);
        save_stocks(&[stock()]).unwrap();
        save_settings(&Settings { language: "zh-CN".into(), ..Settings::default() }).unwrap();
        post_state(None, Some("设置已保存".into())).unwrap();
        let reply: Value = serde_json::from_str(&host.view_messages().pop().unwrap().1).unwrap();
        assert_eq!(reply["settings"]["language"], "zh-CN");
        assert_eq!(reply["stocks"][0]["name"], "茅台");
        assert_eq!(reply["message"], "设置已保存");
    }

    #[test]
    fn pinyin_display_converts_chinese_without_losing_codes() {
        let converted = pinyin_text("股价提醒：贵州茅台 sh600519");
        assert!(converted.contains("gui zhou mao tai"), "{converted}");
        assert!(converted.contains("sh600519"));
        assert!(!converted.chars().any(is_han), "{converted}");
    }

    #[test]
    fn pinyin_state_transliterates_names_but_preserves_storage() {
        let host = MockHost::install().with_capabilities(&["storage"]);
        save_stocks(&[stock()]).unwrap();
        save_settings(&Settings { language: "pinyin".into(), ..Settings::default() }).unwrap();
        post_state(None, Some("设置已保存".into())).unwrap();
        let reply_text = host.view_messages().pop().unwrap().1;
        let reply: Value = serde_json::from_str(&reply_text).unwrap();
        assert_eq!(reply["settings"]["language"], "pinyin");
        assert_eq!(reply["stocks"][0]["name"], "mao tai");
        assert_eq!(reply["message"], "she zhi yi bao cun");
        assert!(!reply_text.chars().any(is_han), "{reply_text}");
        assert_eq!(load_stocks().unwrap()[0].name, "茅台");
    }

    #[test]
    fn saving_an_unchanged_pinyin_name_preserves_the_chinese_name() {
        let host = MockHost::install().with_capabilities(&["storage"]);
        save_stocks(&[stock()]).unwrap();
        save_settings(&Settings { language: "pinyin".into(), ..Settings::default() }).unwrap();
        let message = json!({
            "op": "save",
            "stock": { "id": "s1", "code": "sh600519", "name": "mao tai", "alertsEnabled": true }
        });
        let mut plugin = StockRecord;
        plugin.handle(VIEW, ViewEvent::Message(message.to_string()), &host.invocation()).unwrap();
        assert_eq!(load_stocks().unwrap()[0].name, "茅台");
        let reply: Value = serde_json::from_str(&host.view_messages().pop().unwrap().1).unwrap();
        assert_eq!(reply["action"], "save");
        assert_eq!(reply["stocks"][0]["name"], "mao tai");
    }

    #[test]
    fn hidden_wechat_secret_is_preserved_but_never_sent_to_the_view() {
        let host = MockHost::install().with_capabilities(&["storage"]);
        save_wechat(&wechat_config()).unwrap();
        let message = json!({
            "op": "wechat-settings",
            "wechat": {
                "enabled": false,
                "appId": "wx1234567890abcdef",
                "appSecret": "",
                "openId": "openid_test_user",
                "templateId": "template_test_id"
            }
        });
        let mut plugin = StockRecord;
        plugin.handle(VIEW, ViewEvent::Message(message.to_string()), &host.invocation()).unwrap();
        assert_eq!(load_wechat().unwrap().app_secret, "private_test_secret");
        let reply = host.view_messages().pop().unwrap().1;
        assert!(!reply.contains("private_test_secret"));
        assert!(!reply.contains("appSecret"));
        let reply: Value = serde_json::from_str(&reply).unwrap();
        assert_eq!(reply["action"], "wechat-settings");
        assert_eq!(reply["wechat"]["secretConfigured"], false);
    }

    #[test]
    fn sends_the_original_template_fields() {
        let host = MockHost::install().with_capabilities(&["storage", "net:api.weixin.qq.com"]);
        save_settings(&Settings { language: "zh-CN".into(), ..Settings::default() }).unwrap();
        host.on_fetch(|request| {
            if request.url.contains("/cgi-bin/token") {
                assert!(request.url.contains("appid=wx1234567890abcdef"));
                assert!(request.url.contains("secret=private_test_secret"));
                return Ok(HttpResponse { status: 200, headers: vec![], body: br#"{"access_token":"token_123","expires_in":7200}"#.to_vec() });
            }
            assert!(request.url.ends_with("access_token=token_123"));
            let body: Value = serde_json::from_slice(request.body.as_ref().unwrap()).unwrap();
            assert_eq!(body["touser"], "openid_test_user");
            assert_eq!(body["template_id"], "template_test_id");
            assert!(body["data"]["first"]["value"].as_str().unwrap().contains("Stock Record"));
            assert_eq!(body["data"]["keyword1"]["value"], "1500.00");
            assert!(body["data"]["keyword2"]["value"].as_str().unwrap().contains("0.23"));
            assert!(body["data"]["remark"]["value"].as_str().unwrap().contains("成功"));
            Ok(HttpResponse { status: 200, headers: vec![], body: br#"{"errcode":0,"errmsg":"ok"}"#.to_vec() })
        });
        send_wechat_test(&wechat_config()).unwrap();
        assert_eq!(host.requests().len(), 2);
    }

    #[test]
    fn wechat_network_errors_do_not_echo_the_secret_url() {
        let host = MockHost::install().with_capabilities(&["storage", "net:api.weixin.qq.com"]);
        host.on_fetch(|_| Err(Error::Failed("request failed: secret=private_test_secret".into())));
        let error = send_wechat_test(&wechat_config()).unwrap_err().to_string();
        assert!(!error.contains("private_test_secret"), "{error}");
        assert!(error.contains("网络请求失败"), "{error}");
    }

    #[test]
    fn hidden_wechat_feature_does_not_send_alerts() {
        let host = MockHost::install().with_capabilities(&["storage", "net:qt.gtimg.cn"]);
        save_stocks(&[stock()]).unwrap();
        save_wechat(&wechat_config()).unwrap();
        host.on_fetch(|request| {
            assert!(request.url.starts_with(QUOTES_URL));
            let text = sample("1472.36");
            let (body, _, _) = GBK.encode(&text);
            Ok(HttpResponse { status: 200, headers: vec![], body: body.into_owned() })
        });
        assert_eq!(refresh_data(true).unwrap(), None);
        assert_eq!(host.requests().len(), 1, "only quotes are fetched");
        assert_eq!(refresh_data(true).unwrap(), None);
        assert_eq!(host.requests().len(), 2, "hidden WeChat alerts remain disabled");
    }

    #[test]
    fn refreshes_quotes_and_notifies_only_once_per_condition() {
        let host = MockHost::install().with_capabilities(&["storage", "net:qt.gtimg.cn"]);
        save_stocks(&[stock()]).unwrap();
        host.on_fetch(|request| {
            assert_eq!(request.url, "https://qt.gtimg.cn/q=sh600519");
            let text = sample("1472.36");
            let (body, _, _) = GBK.encode(&text);
            Ok(HttpResponse { status: 200, headers: vec![], body: body.into_owned() })
        });
        assert_eq!(refresh_data(true).unwrap(), None);
        assert_eq!(refresh_data(true).unwrap(), None);
        let stocks = load_stocks().unwrap();
        assert_eq!(stocks[0].current_price, 1472.36);
        assert_eq!(stocks[0].name, "贵州茅台");
        assert_eq!(stocks[0].active_alert, "sell");
        assert_eq!(host.notifications().len(), 1, "the same threshold must not notify twice");
        assert_eq!(host.requests().len(), 2);
    }
}
