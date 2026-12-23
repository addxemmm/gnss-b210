from __future__ import annotations

from fastapi import APIRouter, HTTPException
from pydantic import BaseModel, Field

from ..services import defaults

router = APIRouter(prefix="/api/v1/gnss", tags=["gnss"])

# Status is intentionally explicit: only what the self-developed core currently
# generates is marked "implemented". Everything else is planned.
SIGNALS = [
    # GPS
    {"system": "GPS", "signal": "L1 C/A", "band": "L1", "freq_mhz": 1575.42,
     "modulation": "BPSK(1)", "min_fs_msps": 2.046, "status": "implemented",
     "note": "Demo 自研核心；5 Msps 已验证"},
    {"system": "GPS", "signal": "L1C", "band": "L1", "freq_mhz": 1575.42,
     "modulation": "TMBOC(6,1,4/33) / BOC(1,1)", "min_fs_msps": 2.046, "status": "implemented",
     "note": "Weil 码 + CNAV-2/LDPC + TMBOC；仅自检，无 GNSS-SDR L1C 接收链"},
    {"system": "GPS", "signal": "L2C", "band": "L2", "freq_mhz": 1227.60,
     "modulation": "BPSK(1)", "min_fs_msps": 2.046, "status": "implemented",
     "note": "CM/CL chip 复用 + CNAV 12 s/50 sps；GNSS-SDR 2S 验证"},
    {"system": "GPS", "signal": "L5", "band": "L5", "freq_mhz": 1176.45,
     "modulation": "BPSK(10)", "min_fs_msps": 20.46, "status": "implemented",
     "note": "I5/Q5 + NH10/NH20 + CNAV MT10/11/30/33；GNSS-SDR L5 验证"},
    # Galileo
    {"system": "Galileo", "signal": "E1", "band": "E1", "freq_mhz": 1575.42,
     "modulation": "CBOC(6,1,1/11)", "min_fs_msps": 2.5, "status": "implemented",
     "note": "单系统 I/NAV；2.5 Msps 时退化为 BOC(1,1)，≥12.5 Msps 为完整 CBOC"},
    {"system": "Galileo", "signal": "E5a", "band": "E5a", "freq_mhz": 1176.45,
     "modulation": "BPSK(10)", "min_fs_msps": 20.46, "status": "implemented",
     "note": "E5a-I/E5a-Q + F/NAV 页 1-6；GNSS-SDR 5X 验证"},
    {"system": "Galileo", "signal": "E5b", "band": "E5b", "freq_mhz": 1207.14,
     "modulation": "BPSK(10)", "min_fs_msps": 20.46, "status": "implemented",
     "note": "I/NAV 复用；GNSS-SDR 7X 验证"},
    {"system": "Galileo", "signal": "E6", "band": "E6", "freq_mhz": 1278.75,
     "modulation": "BPSK(5)", "min_fs_msps": 10.23, "status": "planned",
     "note": "C/NAV"},
    # BeiDou
    {"system": "BeiDou", "signal": "B1I", "band": "B1", "freq_mhz": 1561.098,
     "modulation": "BPSK(2)", "min_fs_msps": 4.092, "status": "implemented",
     "note": "D1 电文 + NH20；GEO（D2）暂不发射；TX 用 40.92 MHz MCR"},
    {"system": "BeiDou", "signal": "B2I", "band": "B2", "freq_mhz": 1207.14,
     "modulation": "BPSK(2)", "min_fs_msps": 4.092, "status": "implemented",
     "note": "BDS-2 D1 电文 + NH20（优先 PRN 6-18）；复用 B1I 2046 码；TX 用 40.92 MHz MCR"},
    {"system": "BeiDou", "signal": "B1C", "band": "B1", "freq_mhz": 1575.42,
     "modulation": "BOC(1,1) / QMBOC(6,1,4/33)", "min_fs_msps": 2.046, "status": "implemented",
     "note": "B1C-D/B1C-P + B-CNAV1（BCH+LDPC+CRC）；无 GNSS-SDR B1C 接收链，仅自检"},
    {"system": "BeiDou", "signal": "B2a", "band": "B2", "freq_mhz": 1176.45,
     "modulation": "BPSK(10)", "min_fs_msps": 20.46, "status": "implemented",
     "note": "B2a-D/B2a-P + B-CNAV2（GF(64) LDPC）+ 二级码；无 GNSS-SDR B2a，仅自检"},
    {"system": "BeiDou", "signal": "B2b", "band": "B2", "freq_mhz": 1207.14,
     "modulation": "BPSK(10)", "min_fs_msps": 20.46, "status": "implemented",
     "note": "B2b_I + B-CNAV3（GF(64) LDPC(162,81) + CRC-24Q）；无 GNSS-SDR B2b，仅自检"},
    {"system": "BeiDou", "signal": "B3I", "band": "B3", "freq_mhz": 1268.52,
     "modulation": "BPSK(10)", "min_fs_msps": 20.46, "status": "implemented",
     "note": "复用 D1；GNSS-SDR 捕获/电文通过，PVT 精度待调"},
    # GLONASS
    {"system": "GLONASS", "signal": "G1 C/A", "band": "G1", "freq_mhz": 1602.0,
     "modulation": "BPSK(0.5)", "min_fs_msps": 10.0, "status": "implemented",
     "note": "FDMA k=-7..+6，1602 MHz 中心；GNAV 电文 1-5；GNSS-SDR 1G 验证"},
    {"system": "GLONASS", "signal": "G2 C/A", "band": "G2", "freq_mhz": 1246.0,
     "modulation": "BPSK(0.5)", "min_fs_msps": 10.0, "status": "implemented",
     "note": "FDMA k=-7..+6，1246 MHz 中心，df=0.4375 MHz；复用 G1 C/A 码与 GNAV 1-5"},
    {"system": "GLONASS", "signal": "G3 CDMA", "band": "G3", "freq_mhz": 1202.025,
     "modulation": "BPSK(10)", "min_fs_msps": 20.46, "status": "planned",
     "note": "CDMA"},
    # Other
    {"system": "SBAS", "signal": "L1/L5", "band": "L1/L5", "freq_mhz": 1575.42,
     "modulation": "BPSK(1)/BPSK(10)", "min_fs_msps": 2.046, "status": "planned",
     "note": "SBAS"},
    {"system": "QZSS", "signal": "L1 C/A", "band": "L1", "freq_mhz": 1575.42,
     "modulation": "BPSK(1)", "min_fs_msps": 2.046, "status": "implemented",
     "note": "RINEX J 记录；QZSS 专用 C/A 码（PRN 193-202）；与 GPS L1 同频"},
    # Multi-constellation (1575.42 MHz composite)
    {"system": "Multi", "signal": "L1 (GPS+GAL)", "band": "L1/E1", "freq_mhz": 1575.42,
     "modulation": "BPSK(1) + CBOC", "min_fs_msps": 2.5, "status": "implemented",
     "note": "单 B210 1575.42 MHz 同频合路 GPS L1 C/A + Galileo E1"},
    {"system": "Multi", "signal": "L1 (GPS+GAL+QZSS)", "band": "L1/E1", "freq_mhz": 1575.42,
     "modulation": "BPSK(1) + CBOC", "min_fs_msps": 2.5, "status": "implemented",
     "note": "单 B210 1575.42 MHz 同频合路 GPS L1 C/A + Galileo E1 + QZSS L1 C/A"},
    {
        "system": "Multi",
        "signal": "Wideband (BDS+GPS+GAL)",
        "band": "B1/L1/E1",
        "freq_mhz": 1568.259,
        "modulation": "BPSK(2) + BPSK(1) + CBOC（宽带）",
        "min_fs_msps": 20.46,
        "status": "implemented",
        "note": (
            "单 B210 56 MHz 采样带内数字合路："
            "B1I 1561.098（-7.161 MHz）+ GPS L1/GAL E1 1575.42（+7.161 MHz），"
            "中心 1568.259 MHz；20.46/25 Msps · MCR 40.92/50 MHz；需 /dev/shm ≥ 13 GB"
        ),
    },
    {"system": "QZSS", "signal": "L2/L5", "band": "L2/L5", "freq_mhz": 1227.60,
     "modulation": "BPSK(1)/BPSK(10)", "min_fs_msps": 2.046, "status": "planned",
     "note": "QZSS L2C/L5"},
    {"system": "NavIC", "signal": "L5/S", "band": "L5/S", "freq_mhz": 1176.45,
     "modulation": "BPSK(1)/BPSK(5)", "min_fs_msps": 2.046, "status": "planned",
     "note": "NavIC"},
]


@router.get("/capabilities")
def capabilities() -> dict:
    systems = sorted({s["system"] for s in SIGNALS})
    implemented = [f'{s["system"]} {s["signal"]}' for s in SIGNALS if s["status"] == "implemented"]
    return {
        "systems": systems,
        "implemented": implemented,
        "signals": SIGNALS,
        "note": (
            "已实现 GPS L1 C/A/L1C/L2C/L5、Galileo E1/E5a/E5b、"
            "BeiDou B1I/B1C/B2I/B2a/B2b/B3I、GLONASS G1 C/A/G2 C/A、QZSS L1 C/A、"
            "及 1575.42 MHz 同频多星座合路（GPS+GAL / GPS+GAL+QZSS）与 1568.259 MHz "
            "宽带 B1I+L1+E1 合路；其余为路线图状态。"
        ),
    }


class SignalProfilePatch(BaseModel):
    fs: float | None = Field(default=None, gt=0, le=61_440_000)
    cn0: float | None = Field(default=None, ge=0, le=100)
    gain: float | None = Field(default=None, ge=0, le=100)
    atten_db: float | None = Field(default=None, ge=0, le=90)
    duration_s: float | None = Field(default=None, gt=0, le=3600)
    loop: bool | None = None
    route_hold_s: float | None = Field(default=None, ge=0, le=3600)
    max_sat: int | None = Field(default=None, ge=1, le=64)
    gal_max_sat: int | None = Field(default=None, ge=0, le=64)
    bds_max_sat: int | None = Field(default=None, ge=0, le=64)
    mcr_hz: int | None = Field(default=None, ge=10_000_000, le=61_440_000)
    modulation: str | None = None
    note: str | None = None


@router.get("/profiles")
def profiles() -> dict:
    return {"items": defaults.load_signal_profiles()}


@router.put("/profiles/{signal:path}")
def update_profile(signal: str, req: SignalProfilePatch) -> dict:
    try:
        return defaults.update_signal_profile(signal, req.model_dump(exclude_unset=True))
    except KeyError as exc:
        raise HTTPException(status_code=404, detail=f"unknown signal: {signal}") from exc


@router.delete("/profiles/{signal:path}")
def reset_profile(signal: str) -> dict:
    try:
        return defaults.reset_signal_profile(signal)
    except KeyError as exc:
        raise HTTPException(status_code=404, detail=f"unknown signal: {signal}") from exc
