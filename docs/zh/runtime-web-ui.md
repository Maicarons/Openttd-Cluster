---
title: 运行时 Web 端
description: OTC 服务运行后提供的服务器详情端和管理员管理端。
---

# 运行时 Web 端

运行时 Web 端由正在运行的 OTC 进程提供，和这个 VitePress 文档站是两个东西。

启动 `otc-standalone` 时打开 Web 端口：

```powershell
cargo run -p otc-standalone -- --bind 127.0.0.1 --game-port 3979 --admin-port 3977 --web-port 9180 --snapshot-dir data/snapshots
```

然后打开：

- `http://127.0.0.1:9180/ui/server/`：公开服务器详情端
- `http://127.0.0.1:9180/ui/admin/`：管理员管理端

## 公开详情端

公开详情端使用原生 HTML、CSS、JavaScript 和 layui。它只读取公开 API：

- `GET /api/public/server`
- `GET /api/public/players`
- `GET /api/public/map`
- `GET /api/public/metrics`

数据来自实时 OTC engine、game server 会话表、simulation backend 的 game-info，以及 metrics 计数器。

## 管理端

管理端使用同样的原生前端栈，并要求输入配置里的 admin password。

登录：

```http
POST /api/admin/login
Content-Type: application/json

{"password":"otc-admin"}
```

之后使用返回的 token：

```http
Authorization: Bearer <token>
```

已支持接口：

- `GET /api/admin/overview`
- `GET /api/admin/events`
- `POST /api/admin/rcon`
- `POST /api/admin/save`

`/api/admin/save` 需要启动时传入 `--snapshot-dir`。如果没有快照存储，接口会返回 `409 Conflict`。

## 明确不支持的操作

下面这些接口会检查鉴权，但在运行时补齐对应控制通道之前返回 `501 Not Implemented`：

- `POST /api/admin/broadcast`
- `POST /api/admin/restart`
- `POST /api/admin/players/:id/kick`
- `POST /api/admin/players/:id/ban`

这些能力没有 mock。页面会显示后端返回的错误。
