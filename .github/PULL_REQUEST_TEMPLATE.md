## 解决什么问题

<!-- 用 1–3 句话写清：背景/现象、根因（修 Bug 时）以及本次改动怎么解决。关联 Issue 请使用 Closes #编号 或 Refs #编号。未完成请先开 Draft PR。 -->

- **问题 / 目标：**
- **关联 Issue：** <!-- 例如 Closes #123；无则填 无 -->
- **本次未做（非目标）：** <!-- 如有刻意拆出的后续项，简单写一下 -->

## 涉及范围

- [ ] `crates/lindo-core/`（Rust 共享核心 / 领域状态机）
- [ ] `native-ech/`（DoH / ECH / 原生 TLS 代理）
- [ ] `desktop-tauri/`（Windows / macOS / Linux 桌面端）
- [ ] `composeApp/`（Android 客户端）
- [ ] `harmony-app/`（HarmonyOS NEXT 客户端）
- [ ] `website/` / 文档 / CI 脚本
- [ ] 触及 **Tier-0 受保护核心边界**（登录态 / `_t` / CF 验证 / ECH 路由 / MessageBus / 阅读计时）
- [ ] **仅 PC 端独占功能（PC-Only）**：仅当功能明确只适用于桌面端（键鼠/多标签/桌面 OS 能力）时勾选，需隔离在 `desktop-tauri/src/features/pc-only/`（及/或 `src-tauri/src/pc_only/`）并同步登记到 `docs/PC_ONLY_FEATURES.md`

<!-- 跨端通用规则、Discourse 接口能力或通用 Bug 修复必须说明三端（Desktop / Android / HarmonyOS）对齐情况；禁止将通用功能作为 PC-Only 单独合入。 -->

## AI Review 结论

<!-- 建议合并前运行并行 Code Review（如仓库内 `lindo-reviewer`：core / ui / qa 多路专项审查），并绑定最新 HEAD Commit SHA；P0/P1 需人工对照源码二次核验并清零。纯文档/微小文案改动可标注 N/A 及原因。 -->

- **审查工具 / 范围：** <!-- 例如 lindo-reviewer（core / ui / qa） / N/A（纯文档） -->
- **被审 Commit：** `<!-- 短 SHA -->`
- **结论：** `通过` / `有条件通过` / `需修复` / `N/A`

| 级别 | 数量 | 关键发现与处置（已修 commit / 不修原因 / 无） |
| --- | :---: | --- |
| **P0（阻断）** | 0 | 无 |
| **P1（重要）** | 0 | 无 |
| **P2（建议）** | 0 | 无 |

## 实机 / 模拟器截图（UI / 交互 / 布局改动必填）

<!-- 请直接拖拽上传或用 `gh pr create --attach` 托管到 PR 页面，切勿将截图提交进 git 仓库。 -->
<!-- 纯非 UI 改动请填 `N/A（原因：无可见界面/交互变化）`。无真机条件时请如实写明「仅模拟器 / 未真机验证」，严禁使用旧图或单测输出冒充。 -->

| 端 / 场景 | 设备与系统版本 | 构建类型 | 改前 | 改后 |
| --- | --- | --- | --- | --- |
| <!-- 例：Android 浅色/深色 --> | <!-- 例：Pixel 8 / Android 16 模拟器 --> | <!-- Debug / Preview / Release --> | <!-- 截图或无 --> | <!-- 截图 --> |
| <!-- 例：HarmonyOS / Desktop --> | <!-- 例：Mate 70 / macOS 15 --> | <!-- Preview / Release --> | <!-- 截图或无 --> | <!-- 截图 --> |

## 自动化验证证据（贴本次实跑新鲜结果）

<!-- 只写本次实际运行过的命令与新鲜计数（vitest / cargo / junit），禁止引用旧数据；Gradle 请注明 executed 或 FROM-CACHE / UP-TO-DATE。 -->

- [ ] `scripts/fast-verify.sh ...`：<!-- 贴命令与 pass/fail 数量 -->
- [ ] 如触及 Tier-0：Core 黄金不变式 BDD 套件与 `bridge::tests` 通过
- [ ] 如涉及桌面 UI/CSS/布局：`--with-ui-layout` 多视口几何检查通过
- [ ] 如涉及 Android 打包/大 Composable：`verify_android_bytecode.py` 通过
- [ ] 如涉及 `crates/lindo-core` / `native-ech` 且需发包：说明是否已按需更新移动端 `.so`

## 风险与回滚

- **兼容性 / 迁移 / 风险点：** <!-- 例如无；或涉及配置迁移/网络路由/三端行为变化 -->
- **回滚方式：** <!-- 例如直接 revert 本 PR 提交即可 -->

## 提交前自检

- [ ] PR 标题符合 Conventional Commits（如 `fix(android): ...`、`feat(reader): ...`）
- [ ] 改动最小且内聚，无无关顺手重构；未私自修改锁步版本号清单
- [ ] 跨端网络/会话/业务规则单轨落在 `crates/lindo-core` / `native-ech`，未在多端散落双轨补丁
- [ ] 无敏感信息（Cookie、`_t`、Token、原始私密诊断日志、真实邀请码）
- [ ] 新增测试保护真实用户契约（BDD / 确定性 TDD），无源码字符串断言或 `Ref*` 镜像测试
