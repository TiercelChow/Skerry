# 任务字段上传协议与实现边界

日期：2026-12-12。属于 B1 公共同步基础的第一项写入能力。完整目标见[离线设计](2026-12-11-local-first-bidirectional-sync.md)，读取接口见[读取协议](2026-12-12-task-text-feed-protocol.md)。

## 当前能力

握手增加 `task_field_updates`。`POST /v2/sync/push` 已支持 `task.update`，字段限于 title、description、start_date、end_date、importance。未声明 `bidirectional_commands`，状态、移动、归档和附件等命令尚不开放。[后续新增协议](2026-12-12-task-create-sync.md)补充根任务、子任务和进展。现有客户端启动和页面不调用新上传器，离线编辑保护继续生效。

请求和响应的可执行契约为 [`task-write.schema.json`](../../contracts/sync/task-write.schema.json)。App 维护独立副本，Rust 的真实路由测试和客户端网络测试共同校验该契约。

## 请求及处理

请求包含 protocol=2、identity、device_id 和 operations，沿用完整命令信封。每批 1–20 个操作，HTTP 请求上限 1 MiB；每条命令和整个批次分别受限。所有信封先完成严格解码，重复 JSON 键、未知信封字段、缺少 base、非法依赖等结构错误会在执行任何操作前拒绝。

每个有效信封独立执行事务：

1. 使用与 v1 TaskService 相同的聚合写入锁。v1 内部将文档键转成 SHA-256 锁键，与同步 aggregate_id 对齐；同字段竞争不会在两个入口各自加锁后互相覆盖。
2. SyncStore 先检查身份、请求哈希、已有收据和依赖。同编号同请求返回原收据；同编号不同请求返回 OPERATION_ID_REUSED。
3. 在事务中读取最新任务文档，校验实体 UUID、聚合归属和目标实体的 wire revision。base 可以是已知服务器版本，或同设备/同身份/同聚合的已确认前序操作；前序收据必须包含本次目标任务。
4. patch 必须非空、只含开放字段且不含 null。preconditions 必须准确覆盖相同字段。基线不可超前；受影响字段只有仍等于前置值，或已经等于目标值，才可继续。标题比较使用同样的首尾空白归一化。
5. 不同字段的并发修改保留最新文档中其他字段；同字段不同值返回 CONFLICT。应用修改时复用 v1 的 TaskPatch 逻辑和完整领域校验，合并后日期、标题、长度和树约束均须有效。
6. 在持有的同一个 SQLite 连接中保存任务行、语义变更、版本头和原始操作收据。保存函数不另开事务，也不再生成一条 server 来源的重复日志。任一步失败则整体回滚。

wire revision 与 TaskDocument/TaskNode 的领域 revision 不可混用。服务器生成规范化内容和时间；client_time 不决定胜负。任务文档版本令牌延用现有规则，v1 仍能读取和编辑同步后的任务。

## 返回结果

响应 identity 与请求一致，results 与 operations 对应。HTTP 200 只说明批次完成处理，不表示全部操作成功。

| status | 内容与含义 |
| --- | --- |
| accepted | 完整 receipt；error_code、message 为 null |
| conflict | CONFLICT / ENTITY_DELETED；无 accepted 收据；保留本机内容 |
| rejected | 请求语义、聚合、日期或编号复用等确定错误 |
| unsupported | COMMAND_UNSUPPORTED；该领域命令尚未开放 |
| deferred | 依赖未确认或内部暂时失败；不能当作成功，也不删除队列 |

accepted 收据包含 operation_id、transaction_id、server_seq 字符串、目标 wire revision、非空 canonical_changes 和 result。每条操作的规范化结果与业务写入共同提交，因此响应丢失后仍可通过 `/v2/sync/receipts` 查回。当前只持久化 accepted 收据；失败结果不生成成功收据，客户端对确定失败保留阻塞记录，不改写原请求后重发。

## 客户端上传器

`SyncPushClient` 是显式调用组件，与读取器共用传输边界。开始时要求工作空间已经绑定身份，握手核对该身份与写入能力；不会把未绑定草稿自动上传到首次连接的任意服务器。

- 单实例单飞。启动恢复 sending 为 outcome_unknown。
- 已发送操作先查原收据，accepted 则原子确认；unknown 才用原 ID 和不可变请求重试，不生成替代 ID。
- task.update 需要字段更新能力。任务、子任务和进展新增还需 task_creations。未支持的命令保留并计为 unsupported；不以单项未支持阻止后面的独立任务。
- 冲突/确定拒绝保存阻塞原因及本机副本。依赖未确认的命令保留，独立命令继续处理。
- 每轮读取最多 100 项，扫描位置持久化；重启和下一轮从后面继续，末尾再从头扫描。大量冲突或未支持操作不会使后续独立修改永远停在第一页。
- 网络错误、响应结构/身份错误或本机提交失败，操作保留为结果不明，后续查收据恢复。
- 返回 accepted、blocked、unsupported 与 hasPending。hasPending 包括阻塞及本轮中新产生的编辑，不能仅凭本轮 accepted 数量显示“全部已同步”。

## 收据与本机投影

`acceptRemoteReceipt` 核对空间、操作编号、原操作确实发送过、事务 UUID、目标实体和 revision，以及完整规范化变更。

在同一个本机事务内写收据、只确认对应 outbox 操作、清除该操作的阻塞、更新服务器基线并重建剩余本机投影。更晚编辑和依赖继续保留。

如果当前基线比收据更新，不回退基线，而是用当前基线重建投影；否则“先收到别端更新、再收到自己的旧收据”会错误地让旧的可见内容滞留。收据不推进读取游标，避免跳过较早的其他设备修改。重复收据必须逐字节规范化一致。

读取器与上传器都是基础组件，尚未接入统一前后台调度。多个独立实例的数据库任务租约、连接切换取消、重试退避、冲突解决界面和全部领域命令继续在后续批次实现。

## 验证与交付边界

服务端使用临时数据库和真实路由，覆盖真实 v1 修改可见、原收据重放、编号复用、独立字段合并、同字段冲突、非法日期、事务回滚、操作依赖、共用锁与长中文批次。

客户端执行维护源和真实临时 SQLite，覆盖收据原子失败、更新基线先到、后续编辑、提交前断线、提交后响应丢失、重启查回原收据、只读服务拒绝上传、冲突隔离与跨页公平扫描。平台和网络边界被替换；不把这些测试或三端构建等同于设备运行验收。

本批没有启动/替换用户服务或操作真实数据。完整离线体验还需要状态、移动、归档、附件、本机列表与页面接入，以及时光机和阅境轩后续批次。
