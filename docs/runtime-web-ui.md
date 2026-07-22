---
title: Runtime Web UI
description: Server detail and admin web interfaces exposed by a running OTC server.
---

# Runtime Web UI

The runtime web UI is served by the running OTC process. It is separate from this VitePress documentation site.

Start `otc-standalone` with the web port enabled:

```powershell
cargo run -p otc-standalone -- --bind 127.0.0.1 --game-port 3979 --admin-port 3977 --web-port 9180 --snapshot-dir data/snapshots
```

Then open:

- `http://127.0.0.1:9180/ui/server/` for the public server detail page
- `http://127.0.0.1:9180/ui/admin/` for the administrator console

## Public Page

The public page uses native HTML, CSS, JavaScript, and layui. It reads only public API endpoints:

- `GET /api/public/server`
- `GET /api/public/players`
- `GET /api/public/map`
- `GET /api/public/metrics`

The data comes from the live OTC engine, game server session table, simulation backend game-info, and metrics counters.

## Admin Page

The admin page uses the same native frontend stack and requires the configured admin password.

Login:

```http
POST /api/admin/login
Content-Type: application/json

{"password":"otc-admin"}
```

Use the returned token with:

```http
Authorization: Bearer <token>
```

Supported endpoints:

- `GET /api/admin/overview`
- `GET /api/admin/events`
- `POST /api/admin/rcon`
- `POST /api/admin/save`

`/api/admin/save` requires `--snapshot-dir`. Without a snapshot store, the API returns `409 Conflict`.

## Explicitly Unsupported Actions

These endpoints are authenticated but return `501 Not Implemented` until the runtime has the corresponding control channel:

- `POST /api/admin/broadcast`
- `POST /api/admin/restart`
- `POST /api/admin/players/:id/kick`
- `POST /api/admin/players/:id/ban`

They are not mocked. The UI shows the returned error.
