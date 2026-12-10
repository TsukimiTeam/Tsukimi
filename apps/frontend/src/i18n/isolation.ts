export const isolationEn = {
  title: "Execution permissions", mode: "Execution mode", normal: "Normal execution", isolated: "Security isolation",
  normalHint: "The framework and its plugins execute with your current user's permissions.",
  authorizedData: "The original project is writable. Plugins can access instance credentials and granted directories. Internet access permits sending this data to external services.",
  blocked: "Secure execution is unavailable. The platform executor and network enforcement still require implementation and native verification.",
  internet: "Allow internet outbound traffic", lan: "Allowed LAN endpoints", host: "Allowed host services", inbound: "Inbound port mappings",
  address: "IP address", protocol: "Protocol", port: "Port", hostPort: "Host port", guestPort: "Instance port",
  directories: "Additional directories", path: "Absolute directory path", writable: "Allow writes", remove: "Remove",
  addEndpoint: "Add endpoint", addMapping: "Add port mapping", addDirectory: "Add read-only directory",
  stopped: "Stop the instance and wait for its tasks to finish before changing permissions.", save: "Save execution policy",
  changeImpact: "This saves the selected mode and grants. An isolated instance remains blocked until the platform backend is available.",
};
export const isolationZh = {
  title: "运行权限", mode: "运行模式", normal: "普通运行", isolated: "安全隔离",
  normalHint: "框架及其插件使用当前用户权限运行。",
  authorizedData: "原项目目录可读写。插件可以访问实例凭证及授权目录，允许互联网访问时可以将这些内容发送到外部服务。",
  blocked: "安全隔离暂不可运行。平台执行器与网络限制仍需实现并完成原生验证。",
  internet: "允许互联网出站", lan: "允许的局域网端点", host: "允许的宿主机服务", inbound: "入站端口映射",
  address: "IP 地址", protocol: "协议", port: "端口", hostPort: "宿主端口", guestPort: "实例端口",
  directories: "额外授权目录", path: "目录绝对路径", writable: "允许写入", remove: "移除",
  addEndpoint: "添加端点", addMapping: "添加端口映射", addDirectory: "添加只读目录",
  stopped: "变更权限前请停止实例并等待关联任务结束。", save: "保存运行策略",
  changeImpact: "保存所选模式与授权。选择安全隔离的实例会等待平台后端就绪后才允许执行。",
};
