# Stock Record for OpenIDEA

Stock Record is a lightweight watchlist and portfolio tracker for A-shares and Hong Kong stocks. View Tencent quotes, record position costs, and receive price alerts directly in OpenIDEA without repeatedly switching windows.

**English is the primary documentation and default UI language. Simplified Chinese is available in the plugin and in [README.zh-CN.md](README.zh-CN.md).**

## Features

- **Watchlist management**: Add, edit, and delete stocks listed on the Shanghai, Shenzhen, Beijing, and Hong Kong exchanges.
- **Tencent quotes**: View current price, change, percentage change, high/low, turnover rate, volume ratio, average price, and quote time.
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
| `net:qt.gtimg.cn` | Retrieves public quotes for the stocks you add through Tencent's HTTPS quote service. |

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

Click a sortable column header to change its sort order. Drag the right edge of a header to resize the column.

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

- When **Auto-refresh every 10s during trading hours** is enabled, requests run only while at least one market in your list is open.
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

# Local testing: create an unsigned package
openidea-plugin pack . \
  --out dist/handlos23.stock-record-1.0.0.oiplugin

# Release: sign with a publisher key stored outside the source tree
openidea-plugin pack . \
  --key /path/to/handlos23.key \
  --publisher handlos23 \
  --out dist/handlos23.stock-record-1.0.0.oiplugin

# Validate the package and calculate its release SHA-256
openidea-plugin check dist/handlos23.stock-record-1.0.0.oiplugin
sha256sum dist/handlos23.stock-record-1.0.0.oiplugin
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
