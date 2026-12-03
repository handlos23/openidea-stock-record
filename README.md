# Stock Record for OpenIDEA

Stock Record is a lightweight watchlist and portfolio tracker for A-shares and Hong Kong stocks. View Tencent quotes, record position costs, and receive price alerts directly in OpenIDEA without repeatedly switching windows.

**English is the primary documentation and default UI language. Simplified Chinese is available in the plugin and in [README.zh-CN.md](README.zh-CN.md).**

## Features

- **Watchlist management**: Add, edit, and delete stocks listed on the Shanghai, Shenzhen, Beijing, and Hong Kong exchanges.
- **Tencent quotes**: View current price, change, percentage change, high/low, turnover rate, volume ratio, average price, and quote time.
- **Market overview**: Switch between A-share and Hong Kong tabs to see live major-index cards above the watchlist.
- **Multi-period charts**: Double-click any stock row for 1-minute, daily, weekly, or monthly candlesticks with volume and MA5/MA10/MA20 lines, plus a **5-day trend** that plots minute prices over the latest five trading days. Candle charts support 30, 60, or 120 bars. Tencent currently provides 1-minute candles for A-shares only.
- **Automatic refresh**: Refresh every 10 seconds during trading hours and stop automatic requests outside trading hours.
- **Position tracking**: Calculate unrealized profit/loss and return from your buy price, share count, and latest quote.
- **Price alerts**: Receive native OpenIDEA notifications for buy and sell conditions. A persistent condition triggers only once until it clears.
- **English, Chinese, and Pinyin display**: Select **Language › English**, **中文**, or **Pinyin**. English and Chinese preserve original stock names; Pinyin displays tone-free pinyin without rewriting stored Chinese names.
- **Held-position highlighting**: Stocks marked **Currently Held** use a distinct light-blue row background in both light and dark themes.
- **Adjustable table**: Resize columns, sort by multiple fields, and keep your layout between sessions.
- **Local persistence**: Save up to 100 stock records in OpenIDEA's local plugin storage.

## Installation

### From the marketplace

1. Open **Settings › Plugins › Marketplace**.
2. Search for **Stock Record**.
3. Click **Install**, review the requested permissions, and allow them.
4. Open **Stock Record** in the right tool window.

### From a package

1. Download the appropriate `.oiplugin` file from this project's Release page.
2. Open **Settings › Plugins**.
3. Open the gear menu and select **Install Plugin from Package File…**.
4. Select the downloaded package and review its permissions.

## Permissions and data use

Stock Record requests only the following capabilities:

| Capability | Why it is needed |
| --- | --- |
| `storage` | Saves stock records, alert preferences, language, column widths, and sorting in local plugin storage. |
| `net:qt.gtimg.cn` | Retrieves public stock and market-index quotes through Tencent's HTTPS quote service. |
| `net:web.ifzq.gtimg.cn` | Retrieves daily, weekly, and monthly OHLC and volume data for candlestick charts, and minute prices for the five-day trend. |
| `net:ifzq.gtimg.cn` | Retrieves public 1-minute OHLC and volume data for A-share charts. |

The plugin does not request project-file, editor, clipboard, or process-execution access. Quote requests include your stock codes. Buy prices, share counts, and alert prices are not sent as quote request parameters.

## Quick start

1. Click **Add Stock**.
2. Enter a stock code:
   - `600519` is normalized to `sh600519`.
   - `000001` is normalized to `sz000001`.
   - Full codes such as `bj920001` and `hk00700` are also supported.
3. Optionally enter a buy price, share count, sell alert price, and buy alert price.
4. Save the record and click **Refresh Quotes**, or enable automatic refresh.
5. To calculate unrealized P/L, enter a buy price and share count and select **Currently Held**.

Click a sortable column header to change its sort order. Drag the right edge of a header to resize the column. Use the **A-shares / Hong Kong** tabs above the table to switch index overviews, and double-click a stock row to open its chart. Select **1m K / Daily K / Weekly K / Monthly K / 5D**. Candle charts offer a 30/60/120-bar range; the 5-day trend instead shows the latest five trading days at minute resolution, with session dividers and hover or keyboard inspection.

## Language

The toolbar's **Language** selector switches the interface and plugin messages between English, Simplified Chinese, and Pinyin. English is the default for new installations. The selection is saved locally.

English and Chinese modes never rewrite stock names or stored records. Chinese stock names remain Chinese in English mode, and all fields remain editable. Pinyin mode restores the original tone-free pinyin display for UI text, stock names, and notifications while preserving the underlying Chinese data; the name field is read-only to prevent an unchanged pinyin display name from overwriting the Chinese original.

Stocks marked **Currently Held** are highlighted with a light-blue row background so they can be distinguished from watchlist-only records at a glance.

## Automatic refresh and trading hours

Trading hours are evaluated in the Asia/Shanghai time zone on weekdays:

| Market | Morning session | Afternoon session |
| --- | --- | --- |
| A-shares (Shanghai, Shenzhen, Beijing) | 09:30–11:30 | 13:00–15:00 |
| Hong Kong stocks | 09:30–12:00 | 13:00–16:00 |

- When **Auto-refresh every 10s during trading hours** is enabled, stocks and both market-index tabs refresh whenever either market is open, including when the watchlist is empty.
- Automatic refresh does not run on weekends. Public holidays and unscheduled market closures are not currently detected.
- Manual refresh is available at any time.
- The tool-window page drives automatic refresh. If the IDE unloads that page, it does not continue requesting quotes in the background.

## Alert rules

- **Positive sell alert price**: Notify when the current price rises above it.
- **Negative sell alert price**: Notify to buy when the current price falls below its absolute value.
- **Positive buy alert price**: Notify when the current price falls below it.
- Both the global **Price Alerts** option and the stock's **Enable alerts for this stock** option must be enabled.
- A persistent condition notifies only once. It can trigger again after the condition clears.

## Data and disclaimer

Records and settings are stored in OpenIDEA's local plugin storage. Uninstalling the plugin or changing its plugin ID may prevent existing data from being carried over, so back up important records first.

Quotes come from a third-party network service and may be delayed, unavailable, or different from actual execution prices. Stock Record is for information and record-keeping only and does not provide investment advice.

## Build from source

The project uses Rust, the WebAssembly Component Model, and the OpenIDEA Plugin SDK. Its SDK dependency is pinned to OpenIDEA **v0.1.55**.

```bash
# Run native unit tests
cargo test

# Build the WebAssembly component and validate the manifest
openidea-plugin build

# Required: stage the newly built component before packaging.
# Do not package a stale dist/plugin.wasm from an earlier release.
mkdir -p dist
cp target/wasm32-wasip2/release/openidea_stock_record.wasm dist/plugin.wasm
cmp target/wasm32-wasip2/release/openidea_stock_record.wasm dist/plugin.wasm

# Local testing: create an unsigned package
openidea-plugin pack . \
  --out dist/handlos23.stock-record-1.0.1.oiplugin

# Release: sign with a publisher key stored outside the source tree
openidea-plugin pack . \
  --key /path/to/handlos23.key \
  --publisher handlos23 \
  --out dist/handlos23.stock-record-1.0.1.oiplugin

# Validate the package and calculate its release SHA-256
openidea-plugin check dist/handlos23.stock-record-1.0.1.oiplugin
sha256sum dist/handlos23.stock-record-1.0.1.oiplugin
```

Never commit publisher private keys. Community marketplace publication also requires a public source repository, an open-source license, and a signed package attached to a Release. See the [official marketplace guide](https://openidea.sh/en/plugins/publishing/marketplace.md) for the submission process.

## Project structure

```text
openidea-stock-record/
├── Cargo.toml            # Rust and OpenIDEA SDK dependencies
├── Cargo.lock            # Locked dependency versions
├── plugin.toml           # Identity, English marketplace text, capabilities, contributions
├── README.md             # Primary English documentation, included in the package
├── README.zh-CN.md       # Simplified Chinese documentation
├── LICENSE               # MIT open-source license
├── icon.svg              # Plugin and tool-window icon
├── locales/
│   └── zh-CN.json        # Chinese translations for English manifest text
├── src/
│   ├── lib.rs            # Data, storage, quotes, localized alerts, and tests
│   └── page.html         # Bilingual stock table and editing UI
├── dist/                 # Local build artifacts; not committed
└── target/               # Rust build cache; not committed
```

## Official documentation

- [OpenIDEA Plugin Quickstart](https://openidea.sh/en/plugins/quickstart.md)
- [Manifest](https://openidea.sh/en/plugins/manifest.md)
- [Packaging and signing](https://openidea.sh/en/plugins/publishing/packaging.md)
- [Publish to the marketplace](https://openidea.sh/en/plugins/publishing/marketplace.md)
- [Community registry](https://github.com/l0ng-ai/openidea-plugins)
