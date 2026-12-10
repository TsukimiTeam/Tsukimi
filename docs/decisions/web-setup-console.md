# Web 首次设置代码的终端交付

2026-12-10。用户明确请求命令行首次启动直接显示一次性代码。Server 使用交互式 stdout，或 stdout 重定向时的交互式 stderr，直接显示认证生成的同一个代码、访问 origin 和 15 分钟有效期。两个流都非终端时只提示私有 bootstrap.secret 路径，不写代码到普通日志。保留文件是为了后台服务与现有自动化兼容，不再是交互启动的必经步骤。

提示对象不实现 Debug/Serialize，显示后消费，不保存到 Auth、tracing、HTTP、事件或诊断。已有管理员没有提示对象；未初始化重启换码，成功初始化删文件并使代码失效。HTTP/SDK/Schema 冻结不变。测试与部署见 [记录](../internal/web-setup-console.md)。
