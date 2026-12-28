# Lindo Brand v5 ·「书页托光（书 + 烛 + 咖啡）」全端图标设计规范与交付手册

> **状态**：设计定稿、全端静态资产就绪、四端 `lindo-ui` + 主端代码同步落地  
> **设计资产目录**：[`design/brand-v5/`](../design/brand-v5/)  
> **单一数据源 Tokens**：[`design/brand-v5/design-tokens.json`](../design/brand-v5/design-tokens.json)  
> **总览预览图**：[`design/brand-v5/preview/sheet-overview.png`](../design/brand-v5/preview/sheet-overview.png)  
> **生成脚本（可复现）**：[`scripts/generate-brand-v5-assets.py`](../scripts/generate-brand-v5-assets.py)  
> **组件库统一用法**：[`lindo-ui/docs/guides/logo-and-loading-unification.md`](../lindo-ui/docs/guides/logo-and-loading-unification.md)

---

## 1. 核心决策摘要

1. **全新默认品牌标志（Brand v5「书页托光」）**：
   - 将 Lindo 的社区文化与阅读体验抽象为三元一体图标：**翻开的书（`L`）+ 暖光蜡烛（`i`）+ 极简咖啡杯（`n`）**。
   - 基于 `100×100` 光学网格精修：重心居中正对书脊，底部书页留白 `2.6u` 防小尺寸粘连；烛火向外辐射柔光，照亮右侧书页与咖啡杯油层；16px 小尺寸轮廓依旧清晰。
2. **4 款日常底板 + 深浅自动切换（置顶第一组）**：
   - **`emblem_auto`（书页自动 · 新默认）**：深色系统呈现 **朝阳琥珀 (`emblem_amber`)**，浅色系统呈现 **曦白琉璃 (`emblem_ceramic`)**。
   - **`emblem_amber`（朝阳琥珀 · 深色默认）**：深曜石墨底 + 纯净雪白与熔金琥珀。
   - **`emblem_ceramic`（曦白琉璃 · 浅色默认）**：纯净瓷白底 + 炭黑墨色与暖阳琥珀。
   - **`emblem_sunset`（霞光暮金）**：午夜星紫底 + 暖金珊瑚渐层。
   - **`emblem_champagne`（清朗香槟）**：沉稳炭灰底 + 柔和香槟浅金。
3. **既有全部图标 100% 保留、零删除**：
   - **第 2 组 · Brand v4 `Lin` 字标系列（完整保留）**：`lin_auto` / `lin_amber` / `lin_ceramic` / `lin_sunset` / `lin_champagne`（标签为 `Lin 自动 / Lin 琥珀 / Lin 琉璃 / Lin 暮金 / Lin 香槟`）。
   - **第 3 组 · 零度娘经典系列（完整保留）**：`happy` / `classic` / `wink` / `surprised` / `sleepy`（5 款表情，沿用原有底色选择）。
   - **第 4 组 · 极简办公系列（完整保留）**：`official`（LINUX DO）/ `code` / `feather` / `bolt` / `chat`（5 款）。
   - Brand v5「书页托光」与 Brand v4 `Lin` 均标记 `isMascot = false`，开启「隐藏看板娘」时**不会被替换**。
4. **零改构图节日换色皮肤**：
   - [`design/brand-v5/svg/seasonal/`](../design/brand-v5/svg/seasonal/) 附带 `emblem-christmas.svg`（圣诞暖烛）、`emblem-spring.svg`（春节绯烛）、`emblem-midautumn.svg`（中秋夜读），构图完全一致，一键换色即可联动节日主题包。

---

## 2. 跨端图标排序、Key 与升级迁移契约

| 顺序 | 跨端统一 Key | 中文名 | 归属分组 | 跟随系统深浅色 | `isMascot` |
| --- | --- | --- | --- | --- | --- |
| 0 (默认) | `emblem_auto` | 书页自动 | Brand v5 书页托光（默认置顶） | Dark → `emblem_amber` / Light → `emblem_ceramic` | `false` |
| 1 | `emblem_amber` | 朝阳琥珀 | Brand v5 书页托光 | 固定深色默认底板 | `false` |
| 2 | `emblem_ceramic` | 曦白琉璃 | Brand v5 书页托光 | 固定浅色默认底板 | `false` |
| 3 | `emblem_sunset` | 霞光暮金 | Brand v5 书页托光 | 固定午夜暮金底板 | `false` |
| 4 | `emblem_champagne` | 清朗香槟 | Brand v5 书页托光 | 固定炭灰香槟底板 | `false` |
| 5–9 | `lin_auto` / `lin_amber` / `lin_ceramic` / `lin_sunset` / `lin_champagne` | Lin 自动 / Lin 琥珀 / Lin 琉璃 / Lin 暮金 / Lin 香槟 | Brand v4 `Lin` 字标（保留） | `lin_auto` 随系统切换，其余固定 | `false` |
| 10–14 | `happy_*` / `classic_*` / `wink_*` / `surprised_*` / `sleepy_*` | 开心 / 经典 / 眨眼 / 惊讶 / 困困 | 零度娘经典（保留） | 保留原底色逻辑 | `true` |
| 15–19 | `official_*` / `code_*` / `feather_*` / `bolt_*` / `chat_*` | LINUX DO / 代码 / 飞羽 / 闪讯 / 气泡 | 极简办公（保留） | 保留原底色逻辑 | `false` |

### 升级兼容原则（零破坏老用户自定义选择）

- **Rust Core（`crates/lindo-core/src/legacy.rs`）**：`VALID_APP_ICONS` 扩容至 `43` 项（保留全部历史 38 项），新增一次性迁移标记 `app_icon_v5_migrated`：仅当用户此前停留在未自定义的旧默认（`classic_amber` 或 `lin_auto`）时一次性迁至 `emblem_auto`；任何显式自选图标（`lin_ceramic`、`happy_white`、`code_white` 等）升级后原样保留，用户也可随时手动切回 `Lin` 或零度娘。
- **Android（`composeApp`）**：保留全部既有 38 个 `.LauncherIcon_*` `<activity-alias>`，新增 5 个 `.LauncherIcon_emblem_*` 别名并将 `.LauncherIcon_emblem_auto` 设为 `android:enabled="true"`；`AndroidAppIconManager.chooseRestoredLauncherIcon` 自动保护已显式启用的老别名。
- **HarmonyOS NEXT（`harmony-app`）**：`AppScope/resources/{base,dark}/media/` 默认图层切换为 `emblem-ceramic`（浅）/ `emblem-amber`（深），`app.json5` 的 `alternateIcons` 完整收录 Brand v5 固定款 + Brand v4 `Lin` 全部 5 款 + 零度娘与 LINUX DO 全部历史款；`PreferencesStore` 通过 `app_icon_v5_migrated_v1` 仅对未自选老默认执行一次性平滑升级。

---

## 3. 色彩与光学网格规范

| 资产名 | 底板渐变 (`0% → 56% → 100%`) | 主体（书左翼/烛身/杯身） | 光感暖金（烛火/杯油/书右翼） | 烛火柔光晕 | 强调色 |
| --- | --- | --- | --- | --- | --- |
| `emblem-amber` | `#1A1F2B → #0E1118 → #07090D` | `#FFFFFF → #DDE5F3` | `#FFE282 → #FFB038 → #EB7216` | `#FFB340` | `#FFB340` |
| `emblem-ceramic` | `#FFFFFF → #F8FAFD → #EBF0F7` | `#141821 → #293040` | `#FFB83B → #F28418 → #D65A0A` | `#FFAA33` | `#E07A0E` |
| `emblem-sunset` | `#201830 → #120F1E → #090811` | `#FFFFFF → #E8E6F5` | `#FFD166 → #FF8456 → #E04E78` | `#FF8A5C` | `#FF9260` |
| `emblem-champagne` | `#191C22 → #0E1014 → #08090C` | `#FFFFFF → #E5EAF2` | `#FFF0B8 → #F2C453 → #D69724` | `#F2C453` | `#F2C453` |

### 各平台几何安全区

| 平台 | 尺寸与安全区 | 校验方式 |
| --- | --- | --- |
| **macOS `.icns`** | `1024×1024` 透明画布，实体 `824×822`（`100,102,924,924`）+ 标准阴影包络 `888×887` | `generate_macos_app_icon.py compare-icns` 校验通过 |
| **Android Adaptive Icon** | `108×108dp` 纯 `<path>` VectorDrawable，前景 `scale=0.72` 居中（完全位于 `66dp` 安全圆内），附 `<monochrome>` | AAPT 编译 + `verify_android_bytecode.py` |
| **HarmonyOS NEXT 分层图标** | `1024×1024` 满铺 `background.png` + `scale=0.76` 透明 `foreground.png` + `base/dark` 自动切换 | `scripts/sync-harmony-assets.py` + `hvigorw assembleHap` |
| **iOS / iPadOS AppIcon** | `1024×1024` 满铺无圆角无 Alpha RGB PNG + iOS 18+ Tinted 单色版 | `AppIcon-emblem-*-1024.png` |
| **Windows / Linux / Web** | 多帧 `.ico`（`16..256`）、hicolor PNG、`favicon.svg`（CSS `prefers-color-scheme` 自动切换） | `desktop-tauri` & `website/public/` |

---

## 4. 静态资源目录总览（`design/brand-v5/`）

```text
design/brand-v5/
├── design-tokens.json                        # 全色板、路径、排序与安全区单一数据源
├── preview/
│   └── sheet-overview.png                    # 4 日常 + 3 节日 + Dock / Loading / 16px 实测总览
├── svg/
│   ├── emblem-{amber,ceramic,sunset,champagne}.svg
│   ├── emblem-auto.svg                       # prefers-color-scheme 自动深浅切换
│   ├── emblem-monochrome.svg                 # 单色剪影模板
│   ├── emblem-wordmark-{dark,light}.svg      # 横版主标识
│   └── seasonal/emblem-{christmas,spring,midautumn}.svg
├── android/res/
│   ├── drawable/ic_lindo_emblem_{auto,amber,ceramic,sunset,champagne}_{bg,fg}.xml
│   ├── drawable/ic_lindo_emblem_mono.xml
│   ├── drawable-night/ic_lindo_emblem_auto_{bg,fg}.xml
│   ├── mipmap-anydpi-v26/ic_lindo_emblem_{auto,amber,ceramic,sunset,champagne}.xml
│   ├── mipmap-anydpi/ic_lindo_emblem_{auto,amber,ceramic,sunset,champagne}.xml
│   └── mipmap-{mdpi,hdpi,xhdpi,xxhdpi,xxxhdpi}/ic_launcher_emblem_*[_round].png
├── harmonyos/emblem-{amber,ceramic,sunset,champagne}/
│   ├── background.png (1024×1024 RGB)
│   ├── foreground.png (1024×1024 RGBA)
│   ├── layered_image.json
│   └── preview-256.png
├── ios/
│   ├── AppIcon-emblem-{amber,ceramic,sunset,champagne}-1024.png
│   └── AppIcon-emblem-tinted-1024.png
├── desktop/
│   ├── macos/emblem-*.icns + emblem-*-1024.png + tray*.png
│   ├── windows/emblem-*.ico + tray-light.png
│   ├── linux/emblem-*/{512..16}x*.png + tray-light.png
│   └── tauri-icons-dropin/{icon.icns,icon.ico,icon.png,128x128@2x.png,128x128.png,32x32.png,tray.png}
└── web/
    ├── favicon.svg / favicon.png / apple-touch-icon.png / icon-192.png / icon-512.png
    └── emblem-{amber,ceramic,sunset,champagne}/
```

---

## 5. `lindo-ui` 组件库同步

四端 `LindoBrandMark` 已同步默认绘制 Brand v5「书页托光」，同时通过可选属性完整保留 `Lin`：
- **Web React (`@lindo/ui-react`)**：`<LindoBrandMark variant="auto" mark="emblem" />`（默认） / `<LindoBrandMark mark="lin" />`
- **Android Compose (`:lindo-ui-compose`)**：`LindoBrandMark(variant = LindoBrandVariant.AUTO, markStyle = LindoBrandMarkStyle.EMBLEM)` / `LindoBrandMarkStyle.LIN`
- **HarmonyOS NEXT (`@lindo/ui-arkui`)**：`LindoBrandMark({ variant: 'auto', markStyle: 'emblem' })` / `markStyle: 'lin'`
- **iOS / macOS SwiftUI (`LindoUI`)**：`LindoBrandMark(variant: .auto, markStyle: .emblem)` / `.lin`
