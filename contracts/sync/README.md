# Sync v2 基础契约

本目录固定领域命令信封、JCS 字节/哈希样例，以及 `tasks-text-v1` 任务文本读取契约。已开放的读取接口见[协议说明](../../docs/development/2026-12-12-task-text-feed-protocol.md)；task.update 字段上传另见[上传协议](../../docs/development/2026-12-12-task-field-write-protocol.md)。任务、子任务和进展新增见[协议](../../docs/development/2026-12-12-task-create-sync.md)与[共用命令样例](task-create-vectors.json)。另见[任务操作及附件](../../docs/development/2026-12-12-task-actions.md)和[时光机小记及图片](../../docs/development/2026-12-12-memo-sync.md)。

Rust 通过严格解码和共享样例校验；App 在 `shared-sync/contracts/` 保存独立副本，离线构建和测试不要求服务器仓库存在。在 App 根目录执行 `npm run sync:contracts:check` 可核对两个仓库的字节一致性。

业务字段、版本、依赖与日期还要经过语义校验。JSON Schema 结构通过不代表业务命令一定可执行。进展见[实施记录](../../docs/development/2026-12-11-sync-implementation.md)。
