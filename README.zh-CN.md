# Stock Record for OpenIDEA（中文说明）

Stock Record 是一款轻量的自选股与持仓记录工具，让你在 OpenIDEA 中查看 A 股、港股行情，记录持仓成本，并接收到价通知，无需频繁切换窗口。

英文为主要文档和默认界面语言；可以在插件顶部的 **语言** 下拉框中切换为中文或 Pinyin。英文主文档见 [README.md](README.md)。

## 功能亮点

- **自选股管理**：添加、编辑和删除股票记录，支持上交所、深交所、北交所及港股代码。
- **腾讯行情**：展示现价、涨跌、涨幅、最高/最低、换手率、量比、均价和行情时间。
- **大盘概览**：通过 A 股、港股页签查看对应主要指数的实时行情卡片。
- **多周期图表**：双击股票行打开分 K（1 分钟）、日 K、周 K、月 K，以及独立的 **5 日图**；K 线图包含成交量和 MA5/MA10/MA20 均线，支持 30/60/120 根显示范围。5 日图按分钟价格绘制近 5 个交易日的趋势。腾讯 1 分钟 K 线目前仅支持 A 股。
- **交易时段自动刷新**：盘中每 10 秒刷新一次，非交易时段停止自动请求。
- **持仓盈亏**：根据买入价、持仓数量和最新行情计算浮动盈亏及收益率。
- **到价通知**：通过 OpenIDEA 原生通知提示买入或卖出条件，同一持续条件只通知一次。
- **中英文及拼音界面**：在 **语言** 下拉框中选择 English、中文或 Pinyin。中英文模式保留股票名称原文；Pinyin 模式恢复无声调拼音显示，但不改写本地中文数据。
- **持股行高亮**：勾选 **当前持有** 的股票使用独立浅蓝底色，在亮色和暗色主题下都能与仅观察的股票区分。
- **可调整表格**：支持列宽拖动、多字段排序，并在本机保存表格布局。
- **本地持久化**：最多保存 100 条股票记录，重启 IDE 后仍可恢复。

## 安装

### 从插件市场安装

1. 打开 **Settings › Plugins › Marketplace**。
2. 搜索 **Stock Record**。
3. 点击 **Install**，审核并允许插件所需权限。
4. 在右侧工具窗口打开 **Stock Record**。

### 从安装包安装

1. 从本项目的 Release 页面下载对应版本的 `.oiplugin` 文件。
2. 打开 **Settings › Plugins**。
3. 点击齿轮菜单，选择 **Install Plugin from Package File…**。
4. 选择下载的安装包并审核权限。

## 权限说明

Stock Record 仅申请以下权限：

| 权限 | 用途 |
| --- | --- |
| `storage` | 在本机插件存储中保存股票记录、提醒设置、语言、列宽和排序方式。 |
| `net:qt.gtimg.cn` | 通过 HTTPS 请求腾讯行情接口，获取自选股和大盘指数的公开行情数据。 |
| `net:web.ifzq.gtimg.cn` | 打开图表时，获取公开的日 K、周 K、月 K 与成交量数据，以及 5 日图所需的近 5 个交易日分钟价格。 |
| `net:ifzq.gtimg.cn` | 获取 A 股图表的公开 1 分钟 K 线与成交量数据。 |

插件不申请项目文件、编辑器、剪贴板或进程执行权限。行情请求会包含你添加的股票代码；持仓成本、数量和提醒价不会作为行情请求参数发送。

## 快速开始

1. 点击 **添加股票**（英文界面为 **Add Stock**）。
2. 输入股票代码：
   - `600519` 自动识别为 `sh600519`。
   - `000001` 自动识别为 `sz000001`。
   - 也可输入完整的 `bj920001` 或 `hk00700`。
3. 可选填写买入价、持仓数量、卖出提醒价和买入提醒价。
4. 保存后点击 **刷新行情**，或开启自动刷新。
5. 需要计算浮动盈亏时，请填写买入价和持仓数量，并勾选 **当前持有**。

点击可排序的表头可以切换排序方向；拖动表头右边缘可以调整列宽。通过表格上方的 **A 股 / 港股** 页签切换指数概览，双击股票行任意位置可打开图表。图表支持 **分 K / 日 K / 周 K / 月 K / 5 日**；K 线可选择 30/60/120 根显示范围，5 日图则展示近 5 个交易日的分钟价格趋势，并提供交易日分隔线、鼠标悬停和键盘查看。

## 语言设置

通过顶部的 **语言 / Language** 下拉框切换英文、简体中文和 Pinyin。新安装默认使用英文，所选语言会保存在本机。

中英文模式不会改写股票名称或本地记录，英文界面中的中文股票名称仍保持中文，名称等输入字段均可正常编辑。选择 **Pinyin** 后恢复之前的无声调拼音模式：界面、股票名称和通知以拼音显示，底层中文数据保持不变；名称输入框设为只读，避免未修改的拼音名称覆盖原始中文名称。

勾选 **当前持有** 的股票行会显示浅蓝底色，便于快速区分实际持股和仅观察的股票。

## 自动刷新与交易时段

自动刷新按北京时间和工作日判断交易时段：

| 市场 | 上午时段 | 下午时段 |
| --- | --- | --- |
| A 股（沪深北） | 09:30–11:30 | 13:00–15:00 |
| 港股 | 09:30–12:00 | 13:00–16:00 |

- 开启 **交易时段每 10 秒自动刷新** 后，只要 A 股或港股任一市场处于交易时段，就会刷新自选股和两个指数页签；自选股为空时也会刷新指数。
- 周末不自动刷新；当前版本不判断法定节假日和临时休市。
- 手动刷新不受交易时段限制。
- 自动刷新由工具窗口页面触发；页面被 IDE 卸载时不会继续在后台请求行情。

## 提醒规则

- **卖出提醒价为正数**：现价高于该值时通知。
- **卖出提醒价为负数**：现价低于其绝对值时通知买入。
- **买入提醒价为正数**：现价低于该值时通知。
- 全局 **到价通知** 和单只股票的 **启用此股票提醒** 均需开启。
- 同一持续条件只通知一次；条件消失后可以再次触发。

## 数据与免责声明

股票记录和设置保存在 OpenIDEA 的本机插件存储中。卸载插件或更换插件 ID 后，原有数据可能不会自动迁移，请在操作前自行备份重要记录。

行情来自第三方网络服务，可能延迟、暂时不可用或与实际成交行情存在差异。本插件仅用于信息记录和辅助查看，不构成任何投资建议。

## 从源码构建

项目使用 Rust、WebAssembly Component Model 和 OpenIDEA Plugin SDK，源码依赖固定到 OpenIDEA **v0.1.55**。

```bash
cargo test
openidea-plugin build

# 必须先把本次新编译的 WASM 放入 dist，再执行打包。
# 不要直接使用旧版本遗留的 dist/plugin.wasm。
mkdir -p dist
cp target/wasm32-wasip2/release/openidea_stock_record.wasm dist/plugin.wasm
cmp target/wasm32-wasip2/release/openidea_stock_record.wasm dist/plugin.wasm

# 本地测试：生成未签名安装包
openidea-plugin pack . \
  --out dist/handlos23.stock-record-1.0.1.oiplugin

# 发布版本：私钥应保存在源码目录之外
openidea-plugin pack . \
  --key /path/to/handlos23.key \
  --publisher handlos23 \
  --out dist/handlos23.stock-record-1.0.1.oiplugin

openidea-plugin check dist/handlos23.stock-record-1.0.1.oiplugin
sha256sum dist/handlos23.stock-record-1.0.1.oiplugin
```

不要将发布者私钥提交到源码仓库。社区插件市场还要求公开源码仓库、开源许可证，以及附加到 Release 的签名安装包；实际上架流程见[官方市场发布文档](https://openidea.sh/zh/plugins/publishing/marketplace.md)。

## 项目结构

```text
openidea-stock-record/
├── Cargo.toml            # Rust 与 OpenIDEA SDK 依赖
├── Cargo.lock            # 锁定的依赖版本
├── plugin.toml           # 插件身份、英文市场描述、权限与贡献点
├── README.md             # 英文主文档，也会包含在安装包中
├── README.zh-CN.md       # 中文说明
├── LICENSE               # MIT 开源许可证
├── icon.svg              # 插件与工具窗口图标
├── locales/
│   └── zh-CN.json        # 英文清单文本的中文翻译
├── src/
│   ├── lib.rs            # 数据模型、存储、行情、双语提醒与测试
│   └── page.html         # 中英文股票表格和编辑界面
├── dist/                 # 本地构建产物，不提交源码仓库
└── target/               # Rust 编译缓存，不提交源码仓库
```

## 官方文档

- [OpenIDEA Plugin Quickstart](https://openidea.sh/en/plugins/quickstart.md)
- [Manifest](https://openidea.sh/en/plugins/manifest.md)
- [Packaging and signing](https://openidea.sh/en/plugins/publishing/packaging.md)
- [发布到插件市场](https://openidea.sh/zh/plugins/publishing/marketplace.md)
- [Community registry](https://github.com/l0ng-ai/openidea-plugins)
