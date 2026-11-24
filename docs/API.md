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

## 4.1 一键任务台（实际实现）

| 方法 | 路径 | 说明 |
|---|---|---|
| GET | `/quick/status` | 设备/FPGA/TX 门禁 + 当前会话状态 + 已解析默认参数 |
| POST | `/quick/start` | 一键生成并发射；立即返回会话，后台线程执行 |
| POST | `/quick/stop` | 停止当前生成/发射进程 |
| GET | `/quick/log?lines=60` | 发射器日志尾部 |
| GET | `/quick/defaults` | 默认参数 + 星历 + 解析出的起始时间 + `signal_profiles` |
| PUT | `/quick/defaults` | 保存默认参数（只需配置一次） |
| GET | `/time/scales?utc=...` | UTC 转 GPS / Galileo GST / BDT 周与周内秒，供任务台仿真时间卡片使用 |
| GET | `/settings` | 运行配置 + UI 设置（时区、自动外推、自动系统参数） |
| PUT | `/settings/ui` | 保存显示时区等 UI 设置 |

`POST /quick/start`：

```json
{
  "mode": "static",
  "signal": "GPS L1 C/A",
  "lat": -1.2864,
  "lon": 36.8172,
  "alt": 1795,
  "preset": "car_city",
  "motion_speed_mps": 10,
  "motion_accel_mps2": 1.5,
  "motion_decel_mps2": 1.5,
  "stop_at_end_s": 10,
  "duration_s": 300,
  "fs": 4092000,
  "cn0": 50,
  "gain": 89.75,
  "atten_db": 0,
  "max_sat": 12,
  "bds_max_sat": 10,
  "route_hold_s": 180,
  "start": "2026-11-24T05:30:00Z",
  "tx": true,
  "loop": true,
  "geometry": {"type": "LineString", "coordinates": [[36.8172,-1.2864],[36.8272,-1.2864]]},
  "segments": [
    {"geometry": {"type": "LineString", "coordinates": [[36.8172,-1.2864],[36.8222,-1.2864]]}, "speed_mps": 10, "stop_s": 20},
    {"geometry": {"type": "LineString", "coordinates": [[36.8222,-1.2864],[36.8242,-1.2864]]}, "speed_mps": 3}
  ]
}
```

- `mode=static` 时忽略 `geometry`；`mode=route` 时必需 `geometry` 和 `preset`。
- `segments` 可选；提供后按段生成轨迹，每段可覆盖 `speed_mps/accel_mps2/decel_mps2/stop_s`，留空用任务级/预设值。`stop_s>0` 在该段终点停车等待。非持续任务会把 `duration_s` 自动延长到覆盖整条路线。
- `motion_speed_mps/motion_accel_mps2/motion_decel_mps2/stop_at_end_s` 为任务级覆盖，留空用预设。
- `signal` 支持 `GPS L1 C/A`、`Galileo E1`、`BeiDou B1I`，一次只发一个系统；其它返回 400。
- `start` 为 UTC ISO 时间；省略时用默认参数里的 `start_mode`（当前时间/星历中点/自定义）。该时间会写入所选系统的导航电文。
- `fs/cn0/gain/max_sat/gal_max_sat/bds_max_sat/route_hold_s` 可覆盖默认值；前端选择系统时会自动套用 `signal_profiles`。
- `loop=true`（默认）启用持续流式发射：分块写入 `/dev/shm`（GPS 2.5 Msps 为 300 s，B1I 4.092 Msps 自适应为 180 s），`gnss-tx --follow-dir` 连续播放并在播完后删除；直到 `/quick/stop`。`duration_s` 在持续模式下不限制总时长。
- `loop=false` 时按 `duration_s` 单次生成 + 发射。
- `duration_s/cn0/gain` 省略则用默认参数；`start` 省略则用星历有效期中点。
- `tx=true` 且 `GNSS_ALLOW_TX=0` 返回 `403`；已有任务运行时返回 `409`。

`GET /quick/status` 会话字段：

```json
{
  "session": {
    "id": "s_050412",
    "state": "transmitting",
    "mode": "static",
    "progress": 1.0,
    "job_id": "j_42a6385a29",
    "job_state": "finished",
    "tx_running": true,
    "tx_started_at": "2026-11-23T05:04:58Z",
    "tx_sent_s": 44.1,
    "tx_duration_s": 30,
    "live": false,
    "chunks_generated": 0,
    "artifacts": ["manifest.json","rf.iq","rf.sigmf-meta","truth.csv"],
    "message": "正在发射 GPS L1 C/A"
  },
  "device": {"found": true, "serial": "2548123", "usb": "5000M", "fpga_ok": true, "gpsdo": false},
  "tx_allowed": true,
  "defaults": {"defaults": {}, "ephemeris": {}, "start": "2026-11-22T11:59:50Z", "available_ephemeris": []}
}
```

`state`：`queued → generating → starting_tx → transmitting → done`（失败 `failed`，仅生成 `ready`，中止 `stopped`）。

## 5. 设置/校准

| 方法 | 路径 | 说明 |
|---|---|---|
| GET/PUT | `/settings` | 地图 provider/key、端口、token、路径 |
| GET/PUT | `/calibration/{deviceId}` | 功率/时延/相位/时钟 |
| POST | `/calibration/{deviceId}/measure` | 触发回环测量（可选） |

## 6. 安全

- 所有写操作要求 token（当前局域网部署未启用 token）。
- 真实发射：`GNSS_ALLOW_TX=1` + `POST /jobs/{id}/tx` 的 `{"mode":"tx","confirm":true}`；`/quick/start` 的 `{"tx":true}` 同样受 `GNSS_ALLOW_TX` 门禁。
- `antenna` 空口发射在 v1 不支持；只允许传导/屏蔽。
- 请求体/响应日志脱敏（token、密码、key）。
