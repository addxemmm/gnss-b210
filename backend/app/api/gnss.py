from __future__ import annotations

from fastapi import APIRouter

router = APIRouter(prefix="/api/v1/gnss", tags=["gnss"])

# Status is intentionally explicit: only what the self-developed core currently
# generates is marked "implemented". Everything else is planned.
SIGNALS = [
    # GPS
    {"system": "GPS", "signal": "L1 C/A", "band": "L1", "freq_mhz": 1575.42,
     "modulation": "BPSK(1)", "min_fs_msps": 2.046, "status": "implemented",
     "note": "Demo 自研核心；5 Msps 已验证"},
    {"system": "GPS", "signal": "L1C", "band": "L1", "freq_mhz": 1575.42,
     "modulation": "TMBOC(6,1,4/33)", "min_fs_msps": 14.32, "status": "planned",
     "note": "需 BOC(6,1)/LDPC"},
    {"system": "GPS", "signal": "L2C", "band": "L2", "freq_mhz": 1227.60,
     "modulation": "BPSK(1)", "min_fs_msps": 2.046, "status": "planned",
     "note": "CM/CL TDM"},
    {"system": "GPS", "signal": "L5", "band": "L5", "freq_mhz": 1176.45,
     "modulation": "BPSK(10)", "min_fs_msps": 20.46, "status": "planned",
     "note": "I5/Q5 + NH20 + CNAV"},
    # Galileo
    {"system": "Galileo", "signal": "E1", "band": "E1", "freq_mhz": 1575.42,
     "modulation": "CBOC(6,1,1/11)", "min_fs_msps": 2.5, "status": "implemented",
     "note": "I/NAV；2.5 Msps 时退化为 BOC(1,1)，≥12.5 Msps 为完整 CBOC"},
    {"system": "GPS+Galileo", "signal": "L1 C/A + E1", "band": "L1/E1", "freq_mhz": 1575.42,
     "modulation": "BPSK(1) + CBOC(6,1,1/11)", "min_fs_msps": 2.5, "status": "implemented",
     "note": "GPS 与 Galileo 同频叠加，手机可同时使用两星座"},
    {"system": "Galileo", "signal": "E5a", "band": "E5a", "freq_mhz": 1176.45,
     "modulation": "BPSK(10)", "min_fs_msps": 20.46, "status": "planned",
     "note": "F/NAV"},
    {"system": "Galileo", "signal": "E5b", "band": "E5b", "freq_mhz": 1207.14,
     "modulation": "BPSK(10)", "min_fs_msps": 20.46, "status": "planned",
     "note": "I/NAV"},
    {"system": "Galileo", "signal": "E6", "band": "E6", "freq_mhz": 1278.75,
     "modulation": "BPSK(5)", "min_fs_msps": 10.23, "status": "planned",
     "note": "C/NAV"},
    # BeiDou
    {"system": "BeiDou", "signal": "B1I", "band": "B1", "freq_mhz": 1561.098,
     "modulation": "BPSK(2)", "min_fs_msps": 4.092, "status": "planned",
     "note": "D1/D2"},
    {"system": "BeiDou", "signal": "B1C", "band": "B1", "freq_mhz": 1575.42,
     "modulation": "BOC(1,1)+QMBOC", "min_fs_msps": 14.32, "status": "planned",
     "note": "B-CNAV1"},
    {"system": "BeiDou", "signal": "B2a", "band": "B2", "freq_mhz": 1176.45,
     "modulation": "BPSK(10)", "min_fs_msps": 20.46, "status": "planned",
     "note": "B-CNAV2"},
    {"system": "BeiDou", "signal": "B2b", "band": "B2", "freq_mhz": 1207.14,
     "modulation": "BPSK(10)", "min_fs_msps": 20.46, "status": "planned",
     "note": "B-CNAV3"},
    {"system": "BeiDou", "signal": "B3I", "band": "B3", "freq_mhz": 1268.52,
     "modulation": "BPSK(10)", "min_fs_msps": 20.46, "status": "planned",
     "note": "D1/D2"},
    # GLONASS
    {"system": "GLONASS", "signal": "G1 FDMA", "band": "G1", "freq_mhz": 1602.0,
     "modulation": "BPSK(0.5)", "min_fs_msps": 8.0, "status": "planned",
     "note": "14 个频点"},
    {"system": "GLONASS", "signal": "G2 FDMA", "band": "G2", "freq_mhz": 1246.0,
     "modulation": "BPSK(0.5)", "min_fs_msps": 7.0, "status": "planned",
     "note": "14 个频点"},
    {"system": "GLONASS", "signal": "G3 CDMA", "band": "G3", "freq_mhz": 1202.025,
     "modulation": "BPSK(10)", "min_fs_msps": 20.46, "status": "planned",
     "note": "CDMA"},
    # Other
    {"system": "SBAS", "signal": "L1/L5", "band": "L1/L5", "freq_mhz": 1575.42,
     "modulation": "BPSK(1)/BPSK(10)", "min_fs_msps": 2.046, "status": "planned",
     "note": "SBAS"},
    {"system": "QZSS", "signal": "L1/L2/L5", "band": "L1/L2/L5", "freq_mhz": 1575.42,
     "modulation": "同 GPS", "min_fs_msps": 2.046, "status": "planned",
     "note": "QZSS"},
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
        "note": "当前 Demo 仅 GPS L1 C/A；其余为路线图状态，不是已实现。",
    }
