# Lindo「导航与交互」设置页文字未对齐根因分析与三端修复方案（2026-12-28）

> **来源证据**：Android 实机截图（我的 → 导航与交互），红圈标出前 6 行（`启动后自动打开首帖` ～ `锁定手机竖屏浏览`）与后 4 行（`默认打开站内链接` ～ `发现页板块排序`）标题起始左边缘出现明显阶梯式错位  
> **对照源码基线**：`release/v1.2.0`  
> **分析性质**：只读源码核验、像素级布局算术还原与三端对齐修复方案（未修改任何业务源码）

---

## 1. 排障结论一览

| 维度 | 结论 |
| --- | --- |
| **定性** | **`REAL_BUG`**（Android Compose `Arrangement.spacedBy(8.dp)` 与 `Spacer(Modifier.width(6.dp))` 叠加触发双倍间距，导致后 4 行标题整体右偏 **`+8.dp`**；三端同步巡检另发现 HarmonyOS 同页末尾 2 行缺前置图标导致左偏 **`-34.vp`**） |
| **影响端** | **主症状（截图实证）**：Android `composeApp`（我的 → 导航与交互，底部 4 行）<br>**三端同页巡检发现**：HarmonyOS `harmony-app`（我的 → 导航与交互，末尾 2 行排序入口缺图标左偏 `-34.vp`）；Desktop `desktop-tauri` 水平列对齐正常（`53px` 一致） |
| **一句话根因** | Android [`NavigationInteractionSettingsSection`](file:///Users/lucas/Lushuo/lindo/composeApp/src/commonMain/kotlin/do_/linux/lindo/ui/CommunityCustomization.kt#L494-L837) 的前 6 行使用标准组件 `SettingsToggleRow` / `ExpandableSetting`（标题左起点 = `16 + 20 + 14 = 50.dp`），而后 4 行改为手写 `Row`，在已经设置 `horizontalArrangement = Arrangement.spacedBy(8.dp)` 的情况下又插入了 `Spacer(Modifier.width(6.dp))`；在 Jetpack Compose 中 `Spacer` 本身是独立子项，`spacedBy(8.dp)` 会在 `Spacer` **左右两侧各补一次 `8.dp`**，使图标到标题的真实间距变成 `8 + 6 + 8 = 22.dp`（而非作者误算的 `8 + 6 = 14.dp`），导致标题左起点跳到 **`58.dp`**，比上方 6 行及下方的 `50.dp` 分割线整齐右偏 **`+8.dp`**。 |

---

## 2. 像素级布局算术还原（为什么正好错开 8dp）

### 2.1 Android「导航与交互」逐行对照表

统一设计基准（来自 [`LinDoTokens`](file:///Users/lucas/Lushuo/lindo/composeApp/src/commonMain/kotlin/do_/linux/lindo/ui/components/LinDoLayoutPrimitives.kt#L96-L101)）：
- 左侧页边距 `PageHorizontalPadding` = **`16.dp`**
- 前置图标尺寸 `IconM` = **`20.dp`**（占据 `[16.dp, 36.dp]`）
- 图标到标题标准间距 = **`14.dp`**
- **标准标题左起点 / 分割线左缩进** = `16 + 20 + 14` = **`50.dp`**

| 行序 | 设置项 | 实现方式与源码位置 | 图标→标题真实间距 | 标题 X 起点 | 分割线起点 | 对齐结果 |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | 启动后自动打开首帖 | `SettingsToggleRow` ([SettingsControls.kt#L381-L385](file:///Users/lucas/Lushuo/lindo/composeApp/src/commonMain/kotlin/do_/linux/lindo/ui/SettingsControls.kt#L381-L385)) | `Spacer(14.dp)` = **`14.dp`** | **`50.dp`** | `50.dp` | 正常 |
| 2 | 收藏点击行为 | `ExpandableSetting` ([SettingsControls.kt#L160-L162](file:///Users/lucas/Lushuo/lindo/composeApp/src/commonMain/kotlin/do_/linux/lindo/ui/SettingsControls.kt#L160-L162)) | `Spacer(14.dp)` = **`14.dp`** | **`50.dp`** | `50.dp` | 正常 |
| 3 | 悬浮刷新按钮 | `SettingsToggleRow` | **`14.dp`** | **`50.dp`** | `50.dp` | 正常 |
| 4 | 右侧纵向楼层滑块 | `SettingsToggleRow` | **`14.dp`** | **`50.dp`** | `50.dp` | 正常 |
| 5 | 内置浏览器打开外链 | `SettingsToggleRow` | **`14.dp`** | **`50.dp`** | `50.dp` | 正常 |
| 6 | 锁定手机竖屏浏览 | `SettingsToggleRow` | **`14.dp`** | **`50.dp`** | `50.dp` | 正常 |
| 7 | **默认打开站内链接** | 手写 `Row` ([CommunityCustomization.kt#L558-L576](file:///Users/lucas/Lushuo/lindo/composeApp/src/commonMain/kotlin/do_/linux/lindo/ui/CommunityCustomization.kt#L558-L576)) | `8 + 6 + 8` = **`22.dp`** | **`58.dp`** | `50.dp` | **右偏 `+8.dp`** |
| 8 | **启动默认首页页签** | 手写 `Row` ([CommunityCustomization.kt#L630-L647](file:///Users/lucas/Lushuo/lindo/composeApp/src/commonMain/kotlin/do_/linux/lindo/ui/CommunityCustomization.kt#L630-L647)) | `8 + 6 + 8` = **`22.dp`** | **`58.dp`** | `50.dp` | **右偏 `+8.dp`** |
| 9 | **主导航栏排序** | 手写 `Row` ([CommunityCustomization.kt#L746-L757](file:///Users/lucas/Lushuo/lindo/composeApp/src/commonMain/kotlin/do_/linux/lindo/ui/CommunityCustomization.kt#L746-L757)) | `8 + 6 + 8` = **`22.dp`** | **`58.dp`** | `50.dp` | **右偏 `+8.dp`** |
| 10 | **发现页板块排序** | 手写 `Row` ([CommunityCustomization.kt#L792-L803](file:///Users/lucas/Lushuo/lindo/composeApp/src/commonMain/kotlin/do_/linux/lindo/ui/CommunityCustomization.kt#L792-L803)) | `8 + 6 + 8` = **`22.dp`** | **`58.dp`** | 无（末行） | **右偏 `+8.dp`** |

### 2.2 错误写法直击（4 处完全相同的拷贝粘贴模式）

```kotlin
// composeApp/src/commonMain/kotlin/do_/linux/lindo/ui/CommunityCustomization.kt
// 出现于 L567+L571、L637+L641、L752+L756、L798+L802
Row(
    Modifier.fillMaxWidth()
        .heightIn(min = LinDoTokens.SettingRowHeight)
        .padding(horizontal = LinDoTokens.PageHorizontalPadding), // 16.dp
    horizontalArrangement = Arrangement.spacedBy(8.dp),           // ← 子项之间全部插 8.dp！
    verticalAlignment = Alignment.CenterVertically
) {
    Icon(..., Modifier.size(20.dp), ...)                          // [16.dp .. 36.dp]
    // ← Arrangement.spacedBy(8.dp) 自动插入第 1 个 8.dp
    Spacer(Modifier.width(6.dp))                                  // ← Spacer 本身也是子项 (+6.dp)
    // ← Arrangement.spacedBy(8.dp) 自动插入第 2 个 8.dp！
    Text("主导航栏排序", ...)                                      // 起点 = 16 + 20 + 8 + 6 + 8 = 58.dp！
}
```

### 2.3 全量扫描确认

对 `composeApp/src/commonMain/kotlin/**/*.kt` 全量扫描所有 `Arrangement.spacedBy(...)` + `Spacer(Modifier.width(...))` 组合后确认：
- Android 设置二级页其余 4 个分组（`外观与主题`、`阅读与排版`、`账号与社区`、`网络与系统`）均统一使用 `ExpandableSetting`、`SettingsToggleRow`、`LinDoSettingRow`，标题均严格对齐在 **`50.dp`**。
- **整个 Android 设置模块中，仅上述 `CommunityCustomization.kt` 中的 4 个手写行存在该双倍间距 Bug。**

---

## 3. 同屏连带发现的次生视觉不一致（截图可见，建议顺手一并收口）

在核对截图与源码时，还同时发现这 4 个手写行因为**绕开了标准组件 `ExpandableSetting` / `LinDoSettingRow`**，引入了多项本页内肉眼可见的不一致：

| 级别 | 不一致项 | 具体位置与现象 |
| --- | --- | --- |
| **P1** | **`(i)` 说明图标位置与形态割裂** | - 第 2 行 `收藏点击行为`（`ExpandableSetting`）把 `(i)` 放在**右侧**（值文案与箭头之间，`28.dp` 无底框热区 / `15.dp` 图标）。<br>- 第 7 行 `默认打开站内链接` 与第 8 行 `启动默认首页页签` 把 `(i)` 放在**标题右侧紧挨着文字**。<br>- 且第 8 行（[`CommunityCustomization.kt#L654-L666`](file:///Users/lucas/Lushuo/lindo/composeApp/src/commonMain/kotlin/do_/linux/lindo/ui/CommunityCustomization.kt#L654-L666)）给 `(i)` 套了 `26.dp` 圆形底色 `activeChipBg` 且图标是 `14.dp`，与第 7 行的 `28.dp / 15.dp` 无底框及 `AGENTS.md §5` 裸图标规范冲突。 |
| **P1** | **交互态与展开动效缺失** | 这 4 行使用裸 `.clickable(role = Role.Button)` 而非标准 `.rowClickable(...)` + `PointerIcon.Hand`；且第 8、9、10 行直接用 `if (editing...)` 硬切显隐，缺少 `ExpandableSetting` 自带的 `AnimatedVisibility` 折叠动效与 `vertical = 12.dp` 纵向防裁切留白。 |
| **P2** | **同页标题字重 / 字号细微差异** | `ExpandableSetting` 标题为 `15.sp + FontWeight.Medium`（截图中 `收藏点击行为` 比上下开关行略粗一档），`SettingsToggleRow` 为 `15.sp + FontWeight.Normal`，而 `LinDoSettingRow` 为 `16.sp (LinDoTokens.Body) + FontWeight.Normal`。同在二级设置页内建议统一为 `15.sp + FontWeight.Normal`（或统一 `Medium`）。 |

---

## 4. 三端横向巡检（Android / HarmonyOS / Desktop）

按照 `AGENTS.md §6` 三端一等公民对齐规范，同步检查了 HarmonyOS 与 Desktop 的「导航与交互」页：

| 平台 | 对齐现状 | 精确算术与问题点 |
| --- | --- | --- |
| **Android (`composeApp`)** | ❌ **底部 4 行右偏 `+8.dp`** | 前 6 行 `50.dp`，后 4 行 `58.dp`（[`CommunityCustomization.kt#L558-L808`](file:///Users/lucas/Lushuo/lindo/composeApp/src/commonMain/kotlin/do_/linux/lindo/ui/CommunityCustomization.kt#L558-L808)）。 |
| **HarmonyOS (`harmony-app`)** | ❌ **末尾 2 行左偏 `-34.vp`（更明显！）** | - [`ProfileTabView.ets#L2365-L2459`](file:///Users/lucas/Lushuo/lindo/harmony-app/entry/src/main/ets/pages/ProfileTabView.ets#L2365-L2459) 前 7 行使用 `ExpandableSettingRow` / `SettingsToggleRow`，标题起点为 `16 + 20 + 14` = **`50.vp`**。<br>- 末尾 2 行通过 `CustomizationSetting({ orderOnly: true })` 渲染 [`CommunityCustomization.ets#L887-L919`](file:///Users/lucas/Lushuo/lindo/harmony-app/entry/src/main/ets/ui/CommunityCustomization.ets#L887-L919)（`导航顺序`）与 [`L1013-L1044`](file:///Users/lucas/Lushuo/lindo/harmony-app/entry/src/main/ets/ui/CommunityCustomization.ets#L1013-L1044)（`发现页板块顺序`）：**完全缺少 20vp 前置图标与 14vp 间距**，仅由外层 `padding({ left: 16, right: 16 })`（[`L1142`](file:///Users/lucas/Lushuo/lindo/harmony-app/entry/src/main/ets/ui/CommunityCustomization.ets#L1142)）支撑，导致文字直接顶在 **`16.vp`**（与上方图标左齐，比上方标题左偏 **`-34.vp`**），且两行间缺分割线、文案与 Android/Desktop 的 `主导航栏排序` / `发现页板块排序` 不一致。 |
| **Desktop (`desktop-tauri`)** | ✅ **全列对齐正常** | `ExpandableSetting`（[`ProfileSettingPrimitives.tsx#L168`](file:///Users/lucas/Lushuo/lindo/desktop-tauri/src/screens/profile/ProfileSettingPrimitives.tsx#L168)）、`ToggleSettingRow`（[`SettingsScreen.tsx#L594-L614`](file:///Users/lucas/Lushuo/lindo/desktop-tauri/src/screens/SettingsScreen.tsx#L594-L614)）与 `NavigationOrderSettings`（[`NavigationOrderSettings.tsx#L76-L85`](file:///Users/lucas/Lushuo/lindo/desktop-tauri/src/components/NavigationOrderSettings.tsx#L76-L85)）全部统一为 `px-5 (20px)` + `icon (19px)` + `gap-3.5 (14px)` = **`53px`**。唯一轻微 P2 差异是 `ExpandableSetting` 标题为 `font-medium` 而其余两类为 `font-normal`。 |

---

## 5. 推荐修复方案（消灭手写行，回归单一标准行组件）

### 5.1 Android 修复（P0 必做）

**核心原则**：不要只删掉 `Spacer(6.dp)` 凑合，而是让「导航与交互」后 4 行**全部回归标准行组件**，从根源消灭手写行漂移与 D8 冗余字节码。

1. **第 8 / 9 / 10 行（`启动默认首页页签`、`主导航栏排序`、`发现页板块排序`）直接改用 `ExpandableSetting`**（[`CommunityCustomization.kt#L627-L836`](file:///Users/lucas/Lushuo/lindo/composeApp/src/commonMain/kotlin/do_/linux/lindo/ui/CommunityCustomization.kt#L627-L836)）：
   - `ExpandableSetting` 只需要补一个可选 `rowModifier: Modifier = Modifier`（或 `headerModifier`）以透传既有 `testTag("customization_default_feed_sort_toggle")` / `testTag("customization_discover_order_toggle")`，以及可选 `expandedValue: String? = null`（用于排序行展开时右侧显示 `"拖动排序"`，或在 `ExpandableSetting` 中按需保留当前摘要）。
   - 三行立刻自动继承：
     - 严格的 `16 + 20 + 14 = 50.dp` 标题左对齐 + `50.dp` 分割线对齐；
     - 统一的右侧无底框 `(i)` 图标位置与 `28.dp / 15.dp` 热区；
     - 统一的 `rowClickable` 交互反馈与 `AnimatedVisibility` 平滑展开动效；
     - 第 10 行 `发现页板块排序` 传 `showDivider = false`。
   - 同时把 `启动默认首页页签` 展开区直接复用标准 `SettingsChoices`（与 `收藏点击行为` 等行风格完全统一），删掉约 60 行重复手写代码。

2. **第 7 行（`默认打开站内链接`）复用或对齐标准行布局**（[`CommunityCustomization.kt#L555-L625`](file:///Users/lucas/Lushuo/lindo/composeApp/src/commonMain/kotlin/do_/linux/lindo/ui/CommunityCustomization.kt#L555-L625)）：
   - **方案 A（推荐，最彻底）**：给 [`LinDoSettingRow`](file:///Users/lucas/Lushuo/lindo/composeApp/src/commonMain/kotlin/do_/linux/lindo/ui/components/LinDoLayoutPrimitives.kt#L445-L520) 增加可选 `info: String? = null` 参数（复用与 `SettingsToggleRow` / `ExpandableSetting` 完全一致的右侧 `(i)` 无底框说明按钮 + `AnimatedVisibility` 说明区，并将 `height` 改为 `heightIn(min = LinDoTokens.SettingRowHeight)` 防止大字体裁切），然后直接用 `LinDoSettingRow` 渲染 `默认打开站内链接`。
   - **方案 B（最小改动兜底）**：若暂不扩展 `LinDoSettingRow`，则移除第 567 行的 `horizontalArrangement = Arrangement.spacedBy(8.dp)`，改为显式 `Spacer` 布局（与 `SettingsToggleRow` / `ExpandableSetting` 完全同构）：
     ```kotlin
     Row(
         Modifier
             .fillMaxWidth()
             .testTag("customization_default_open_links_row")
             .pointerHoverIcon(PointerIcon.Hand)
             .rowClickable(role = Role.Button) {
                 PlatformAndroidSystemSettings.openAppLinkDefaultSettings?.invoke()
             }
             .heightIn(min = LinDoTokens.SettingRowHeight)
             .padding(horizontal = LinDoTokens.PageHorizontalPadding, vertical = 12.dp),
         verticalAlignment = Alignment.CenterVertically
     ) {
         Icon(LinDoIcons.Link, null, Modifier.size(20.dp), tint = palette.inkSecondary)
         Spacer(Modifier.width(14.dp)) // 严格 16 + 20 + 14 = 50.dp！
         Text(
             text = "默认打开站内链接",
             fontSize = 15.sp,
             color = palette.inkPrimary,
             maxLines = 1,
             overflow = TextOverflow.Ellipsis,
             modifier = Modifier.weight(1f)
         )
         Spacer(Modifier.width(8.dp))
         Text(
             text = if (defaultOpenEnabled) "已开启" else "去开启",
             fontSize = 13.sp,
             fontWeight = if (defaultOpenEnabled) FontWeight.SemiBold else FontWeight.Medium,
             color = if (defaultOpenEnabled) palette.brandGold else palette.activeChipText
         )
         Spacer(Modifier.width(6.dp))
         // 与 ExpandableSetting / SettingsToggleRow 一致：右侧无底框 28dp/15dp (i) 按钮
         Box(
             modifier = Modifier
                 .size(28.dp)
                 .pointerHoverIcon(PointerIcon.Hand)
                 .clickable(role = Role.Button) { appLinkInfoOpen = !appLinkInfoOpen }
                 .semantics { contentDescription = "查看「默认打开站内链接」说明" },
             contentAlignment = Alignment.Center
         ) {
             Icon(
                 LinDoIcons.InfoCircle,
                 null,
                 Modifier.size(15.dp),
                 tint = if (appLinkInfoOpen) palette.activeChipText else palette.inkTertiary
             )
         }
         Spacer(Modifier.width(6.dp))
         Icon(
             LinDoIcons.ChevronRight,
             contentDescription = null,
             modifier = Modifier.size(14.dp),
             tint = palette.inkTertiary
         )
     }
     ```

3. **字重统一（P2 顺手优化）**：
   - 将 [`SettingsControls.kt#L166`](file:///Users/lucas/Lushuo/lindo/composeApp/src/commonMain/kotlin/do_/linux/lindo/ui/SettingsControls.kt#L166) 中 `ExpandableSetting` 标题字重与 `SettingsToggleRow` / `LinDoSettingRow` 保持一致（建议二级设置行统一 `15.sp` + `FontWeight.Normal`，仅一级分组入口 `SettingsGroupEntryRow` 用 `15.5.sp` + `FontWeight.SemiBold` 区分层级）。

---

### 5.2 HarmonyOS 同步修复（P0 三端对齐）

- **归属文件**：[`harmony-app/entry/src/main/ets/ui/CommunityCustomization.ets`](file:///Users/lucas/Lushuo/lindo/harmony-app/entry/src/main/ets/ui/CommunityCustomization.ets#L886-L1159)
- **最小改动**：
  - 当 `this.orderOnly === true`（即渲染在「导航与交互」二级页内）时：
    1. 将 `导航顺序` 与 `发现页板块顺序` 直接改用标准组件 **`ExpandableSettingRow`**（传入 `iconName: 'Layers'`、`title: '主导航栏排序'`、`showDivider: true` 与 `iconName: 'Compass'`、`title: '发现页板块排序'`、`showDivider: false`），并移除外层多余的 `.padding({ left: 16, right: 16 })`（因为 `ExpandableSettingRow` 自身已带 `left: 16, right: 16` + `20vp` 图标 + `14vp` 间距 → 标题精确对齐 **`50.vp`**！）。
    2. 展开后的排序编辑器自带 `left: 16, right: 16`（或 `left: 50, right: 16` 与 Android 一致），与页面内其他展开面板对齐。

---

## 6. 必补验证与门禁

### 6.1 自动化布局几何断言（防止未来再次回归）

- **Android Compose UI 测试**（追加至既有 [`composeApp/src/desktopTest/kotlin/do_/linux/lindo/ui/CommunityCustomizationTest.kt`](file:///Users/lucas/Lushuo/lindo/composeApp/src/desktopTest/kotlin/do_/linux/lindo/ui/CommunityCustomizationTest.kt)）：
  - 渲染 `NavigationInteractionSettingsSection()`，用 `onNodeWithText(...).getUnclippedBoundsInRoot().left` 读取以下每一行标题的左边界 `left`：
    - `启动后自动打开首帖`、`收藏点击行为`、`悬浮刷新按钮`、`右侧纵向楼层滑块`、`内置浏览器打开外链`、`锁定手机竖屏浏览`、`默认打开站内链接`（开启 `supportsAppLinkDefaultSetting` stub）、`启动默认首页页签`、`主导航栏排序`、`发现页板块排序`。
  - **断言所有 10 行标题的 `bounds.left` 误差严格 `<= 0.5.dp`**（修复前第 7–10 行比前 6 行大 `8.dp`，会直接红灯拦截；修复后全部精准落于 `50.dp`）。
  - 同时验证已有 `CommunityCustomizationTest` 点击 `查看「启动默认首页页签」说明`、`主导航栏排序`、`发现页板块排序` 的交互测试全部保持绿灯。

### 6.2 推荐验证命令

```bash
# 1. Android Compose UI 测试 + D8 字节码守卫
scripts/fast-verify.sh --compose-only --ui-tests CommunityCustomizationTest

# 2. HarmonyOS 静态门禁与回归测试
node scripts/test-harmony-typecheck.cjs && node scripts/test-harmony-regressions.cjs
```
