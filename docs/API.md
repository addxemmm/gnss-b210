# API 契约（v1）

Base：`/api/v1`；所有响应 `application/json`；错误 `{code,message,detail}`。
认证：`Authorization: Bearer <token>`（本地可关闭，但默认开启；token 在 `config.local.json`）。

## 1. 健康与设备

| 方法 | 路径 | 说明 |
|---|---|---|
| GET | `/health` | 聚合健康：进程、UHD、设备、FPGA MD5、磁盘、端口 |
| GET | `/devices` | 设备列表（序列号/型号/占用/温度/时钟源） |
| POST | `/devices/{id}/probe` | 重新探测（`uhd_find_devices`/`usrp_probe`） |
| GET | `/devices/{id}/sensors` | 温度/RSSI/LO/REF 锁定 |

`/health` 返回示例：

```json
{
  "ok": true,
  "fpga": {"path": "...", "md5": "f8a3...", "expected": "f8a3...", "ok": true},
  "uhd": {"version": "4.6.0", "device": "b210mini", "serial": "2548123", "usb": "5000M"},
  "clock": {"source": "internal", "gpsdo": false, "ref_locked": false},
  "disk": {"free_gb": 137},
  "jobs": {"active": null, "queued": 0}
}
```

## 2. 场景/路线/运动

| 方法 | 路径 | 说明 |
|---|---|---|
| GET/POST | `/scenes` | 列表/创建 |
| GET/PUT/DELETE | `/scenes/{id}` | 详情/更新/删除 |
| POST | `/routes/plan` | `{mode,waypoints,provider}` → route |
| GET/POST | `/routes` | 列表/保存 |
| GET/PUT/DELETE | `/routes/{id}` | 详情/更新/删除 |
| GET/POST | `/motion-profiles` | 预设/自定义 |
| GET/PUT/DELETE | `/motion-profiles/{id}` | 详情/更新/删除 |
| POST | `/motion-profiles/{id}/validate` | 校验加速度/jerk/横向加速度 |
| POST | `/motion-profiles/{id}/preview` | 返回 10 Hz 轨迹采样（画曲线） |

### 2.1 `POST /routes/plan`

```json
{
  "mode": "driving",
  "provider": "osrm",
  "waypoints": [{"lat": 31.23, "lon": 121.47}, {"lat": 31.24, "lon": 121.48}]
}
```

响应：

```json
{
  "id": "r_...",
  "geometry": {"type": "LineString", "coordinates": [[121.47,31.23],[121.48,31.24]]},
  "distance_m": 1520.3,
  "duration_s": 180.0,
  "steps": [{"instruction": "向东行驶", "distance_m": 300, "maneuver": "depart"}],
  "provider": "osrm",
  "crs": "WGS84"
}
```

## 3. 星历

| 方法 | 路径 | 说明 |
|---|---|---|
| GET | `/ephemeris` | 列表（名称/日期/覆盖范围/校验） |
| POST | `/ephemeris/upload` | multipart 上传 RINEX |
| POST | `/ephemeris/download` | `{provider,date}` 下载 |
| GET | `/ephemeris/{id}` | 详情/覆盖时间线 |
| POST | `/ephemeris/{id}/activate` | 设为当前 |
| DELETE | `/ephemeris/{id}` | 删除 |

## 4. 任务

| 方法 | 路径 | 说明 |
|---|---|---|
| POST | `/jobs` | 创建（`state=queued`） |
| GET | `/jobs` | 列表（分页/状态过滤） |
| GET | `/jobs/{id}` | 详情/进度/产物 |
| POST | `/jobs/{id}/start` | 启动（`202`） |
| POST | `/jobs/{id}/stop` | 停止（`{force:false}`） |
| POST | `/jobs/{id}/restart` | 重启 |
| GET | `/jobs/{id}/events?since=seq` | 事件回放 |
| GET | `/jobs/{id}/logs?tail=500` | 日志尾部 |
| GET | `/jobs/{id}/artifacts/{name}` | 下载 IQ/SigMF/truth/manifest |
| WS | `/ws/jobs/{id}` | 实时事件 |

事件格式：

```json
{"seq": 42, "ts": "2026-11-23T10:00:00Z", "type": "progress", "payload": {"pct": 12.3, "phase": "generating"}}
```

`type`：`state`、`progress`、`log`、`device`、`error`、`artifact`。

## 5. 设置/校准

| 方法 | 路径 | 说明 |
|---|---|---|
| GET/PUT | `/settings` | 地图 provider/key、端口、token、路径 |
| GET/PUT | `/calibration/{deviceId}` | 功率/时延/相位/时钟 |
| POST | `/calibration/{deviceId}/measure` | 触发回环测量（可选） |

## 6. 安全

- 所有写操作要求 token；
- `POST /jobs/{id}/start` 必须带 `tx_mode`（`dry_run|conducted`）和 `safety_ack=true`；
- `tx_mode=antenna` 在 v1 直接拒绝；
- 请求体/响应日志脱敏（token、密码、key）。
