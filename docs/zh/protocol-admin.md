# 管理协议（Admin Protocol）

管理协议是看门狗 / 监控 / RCON 工具用来观察和操控运行中的服务器所用的 TCP 流。
它使用**与游戏协议相同的帧格式**（一个包含自身的 `u16` 小端 `size`，随后一个
`u8` `type`，再是负载），并且使用 **`NETWORK_GAME_ADMIN_VERSION = 3`**。

编解码器在 `otc-proto-admin`。OTC 的 Web 管理界面（`/ui/admin/`）及其 REST API
（`/api/admin/*`）是薄封装：在服务端建立这条连接，再通过 HTTP 暴露 RCON / 轮询。

## 包类型

方向：**A→S** = 管理端→服务器，**S→A** = 服务器→管理端。

| 类型                | 值    | 方向  | 用途 / 负载                              |
|---------------------|-------|------|------------------------------------------|
| AdminJoin           | 0     | A→S  | `password: str`, `name: str`            |
| AdminQuit           | 1     | A→S  | 离开                                     |
| AdminUpdateFrequency| 2     | A→S  | 设置某类的更新频率                       |
| AdminPoll           | 3     | A→S  | 请求某类的快照                           |
| AdminChat           | 4     | A→S  | 以服务器/管理员身份发聊天                |
| AdminRcon           | 5     | A→S  | `command: str`                           |
| AdminGamescript     | 6     | A→S  | 游戏脚本消息                             |
| AdminPing           | 7     | A→S  | 保活                                     |
| AdminExternalChat   | 8     | A→S  | 外部聊天源                               |
| ServerFull          | 100   | S→A  | 服务器已满                               |
| ServerBanned        | 101   | S→A  | 管理端被封禁                             |
| ServerError         | 102   | S→A  | 错误                                     |
| ServerProtocol      | 103   | S→A  | `version: u8` (= 3) 问候包               |
| ServerWelcome       | 104   | S→A  | `server_name: str`, `revision: str`      |
| ServerNewGame       | 105   | S→A  | 新游戏开始                               |
| ServerShutdown      | 106   | S→A  | 服务器关闭中                             |
| ServerDate          | 107   | S→A  | 当前日历日期                             |
| ServerClientJoin    | 108   | S→A  | 某客户端加入                             |
| ServerClientInfo    | 109   | S→A  | 客户端公开信息                           |
| ServerClientUpdate  | 110   | S→A  | 客户端信息变更                           |
| ServerClientQuit    | 111   | S→A  | 某客户端离开                             |
| ServerClientError   | 112   | S→A  | 客户端错误                               |
| ServerCompanyNew    | 113   | S→A  | 公司创建                                 |
| ServerCompanyInfo   | 114   | S→A  | 公司信息                                 |
| ServerCompanyUpdate | 115   | S→A  | 公司信息变更                             |
| ServerCompanyRemove | 116   | S→A  | 公司移除                                 |
| ServerCompanyEconomy| 117   | S→A  | 公司经济快照                             |
| ServerCompanyStats  | 118   | S→A  | 公司统计                                 |
| ServerChat          | 119   | S→A  | 聊天广播                                 |
| ServerRcon          | 120   | S→A  | `colour: u16`, `result: str`（流式）     |
| ServerConsole       | 121   | S→A  | 服务器控制台行                           |
| ServerCmdNames      | 122   | S→A  | 命令名表                                 |
| ServerCmdLogging    | 123   | S→A  | 命令日志                                 |
| ServerGamescript    | 124   | S→A  | 游戏脚本消息                             |
| ServerRconEnd       | 125   | S→A  | `command: str` RCON 输出结束             |
| ServerPong          | 126   | S→A  | 对 AdminPing 的回应                      |

## 连接 / 加入流程

```
A->S  AdminJoin (password, name)
S->A  ServerProtocol (version = 3)
S->A  ServerWelcome (server_name, revision)
A->S  AdminUpdateFrequency / AdminPoll   (订阅各类更新)
...   Server* 更新包持续推送
```

密码错误时服务器发送 `ServerError` / `ServerBanned` 并关闭连接。OTC 引擎通过
HTTP 管理登录（`/api/admin/login`）强制同一密码并签发 bearer token；Web RCON
控制台随后以管理员身份代为执行。

## RCON

```
A->S  AdminRcon (command)
S->A  ServerRcon (colour, line)      # 多行输出时重复
S->A  ServerRconEnd (command)
```

`otc-proto-admin` 用 `build_rcon_result(colour, result)` 与 `build_rcon_end(command)`
构造这些包；服务端 `ServerRcon` 带一个 `u16` 颜色，供客户端给该行上色。

## 保活

`AdminPing` 由 `ServerPong` 回应；工具应周期性 ping，以免服务器把管理端超时断开。

## 参考

- Crate：`otc-proto-admin`（编解码）、`otc-constants`（`NETWORK_GAME_ADMIN_VERSION`）。
- Web 面：`otc-engine` 的 HTTP 处理 `/api/admin/login`、`/api/admin/rcon`、
  `/api/admin/overview`、`/api/admin/events`、`/api/admin/save`。
