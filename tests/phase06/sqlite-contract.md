# Phase 06 · SQLite 定向验收接线

此文档只描述本组的实施边界；完成与否以[原生证据](../../docs/evidence/phase-06/sqlite.md)为准。使用现有 SQLx 和锁定的 SQLite，只在本机另建普通用户测试树，保留现有数据库。生产入口须经 native IPC `local` 判断和逐次 `confirmedSensitive`；读取结果不得进持久化幂等、任务或日志。初始原生范围是 Windows NTFS。数据范围仅实例 `data/db/` 中按文件头验证的 UTF-8 普通 SQLite 文件，跳过凭证命名、链接、sidecar、缓存、大于 64 MiB 的库和管理器自己的 SQLite。默认托管 `instances/` 的项目及数据根外的已登记项目可用，管理器其他内部目录不能当作项目数据读取。

## 调用接口

- `Engine::read_instance_sqlite(id, action, body) -> Result<Value>`：`scan`、`schema`、`query`、`export`。`scan` 请求 `{confirmedSensitive}`；`schema` 另需 `path`；`query` 另需 `table, limit, offset`；`export` 同 query，另需 `format: "csv" | "json"`。均拒绝未知字段/客户端 SQL。建议 `POST /instances/{id}/database/sqlite/{scan,schema,query,export}` 与 `database.sqlite`。
- `scan` → `{items:[{path,bytes,journalMode:"wal"|"rollback"}], limited}`。`schema` → `{path,tables:[{name,columns:[{name,declaredType,notNull,primaryKeyPosition}],indexes:[{name,unique,partial,columns:[string|null]}]}], limited}`。`query` → `{path,table,columns:[string],rows:[[ {kind:"null"|"integer"|"real"|"text"|"text_bytes"|"blob",value:string|null,truncated:bool} ]],nextOffset:number|null}`。`export` → `{format,content,rows,nextOffset}`，有界内联；保持文本/二进制区分，拒绝导出含截断单元格的页，CSV 对电子表格公式前缀降权。类型的无损传输使用 JSON，而不是 CSV。每页最多 100 行，最大偏移 10000，响应最多 256 KiB；分页各自开启只读事务，不承诺跨页冻结在线写入。无原始 SQL、写、虚拟表或连接扩展。
- `Engine::list_sqlite_backups(id, body) -> Result<Value>`：POST `{confirmedSensitive}` → `{items:[SqliteBackupManifest]}`。`Engine::preview_sqlite_restore(id, body) -> Result<Value>`：POST `{backupId,targetPath,confirmedSensitive}` → `{backupId,targetPath,sha256,bytes,revision,conflict:"none"|"occupied",requiresStopped:true}`，只生成新目标复验摘要。
- `Engine::queue_sqlite_backup(transaction,id,action,body,actor) -> Result<Value>`：`create` 请求 `{path,confirmed,confirmedSensitive}`；`restore` 请求 `{backupId,targetPath,revision,confirmed,confirmedSensitive}`。任务为 `instance.sqliteBackup` / `instance.sqliteRestore`，共用 `instance:<id>` 资源键。`Engine::execute_sqlite_backup(work,cancellation) -> Result<Value>`：create 成功结果为 `SqliteBackupManifest`；restore 成功为 `{backupId,targetPath,sha256,bytes,created:true}`。恢复只在管理器停机状态下出版到当前项目已有 `data/db/` 下的空路径，不清理/覆盖原文件，不接受外部归档路径。建议 `/instances/{id}/backups/sqlite/{list,create,preview,restore}`。
- `SqliteBackupManifest` → `{formatVersion:1,backupId,sourcePath,createdAt,bytes,sha256,consistency:"sqlite_online_backup",artifact:"sqlite"}`。`backups/instance-sqlite/<instance>/<backupId>/` 是私有相对目录，清单和 SQLite 快照构成可独立读取的数据迁移工件；不作为全实例包、不携带运行时、凭证文件或 `node_modules`。数据库表内仍可能存储机密，不宣传自动匿名化或加密。跨实例/外部导入、重构环境待验。

## 前置与风险

复用 SQLx `0.8.6` 的 `lock_handle` 和已固定的 `libsqlite3-sys = "=0.30.1"`；Online Backup API 保留普通表的 ROWID，不使用可能改写 ROWID 的 `VACUUM INTO`。可读在线 WAL 需有可安全固定的主文件、WAL 和 SHM；主文件及 WAL 经只读 VFS 打开，SHM 仅供 SQLite 并发协调。其他库须无活动写句柄或恢复所需的 sidecar。归档清单与管理器 SQLite 内的持久任务收据比对，恢复前验证快照字节。停机恢复在目标同卷用独占临时文件句柄 no-replace 迁移；已确认的审计或提交失败只补偿本任务自己新建的对象。若不能确认提交，保留新文件以供本机核查。硬崩溃或断电可能留下无收据归档或已占用目标，不能自动覆盖、删除或当作成功；重试恢复必须重新审阅。
