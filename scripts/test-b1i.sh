#!/usr/bin/env bash
# Run GNSS-SDR on a generated BeiDou B1I IQ16 file (clean-room simulator output).
#
# Usage: scripts/test-b1i.sh <out/rf.iq> <outdir> [sample_rate_hz]
#
# The script reads the satellite IDs from the adjacent truth.csv, writes a
# GNSS-SDR configuration into <outdir>, and runs the receiver.  It needs
# gnss-sdr with the BEIDOU_B1I_* blocks (Ubuntu package 0.0.19 is enough).
set -euo pipefail

IQ="${1:?usage: test-b1i.sh <rf.iq> <outdir> [sample_rate_hz]}"
OUT="${2:?usage: test-b1i.sh <rf.iq> <outdir> [sample_rate_hz]}"
FS="${3:-4092000}"
IQ="$(readlink -f "$IQ")"
mkdir -p "$OUT"
OUT="$(readlink -f "$OUT")"
TRUTH="$(dirname "$IQ")/truth.csv"

if [ ! -f "$TRUTH" ]; then
  echo "missing $TRUTH (run gnss-sim first)" >&2
  exit 1
fi

mapfile -t PRNS < <(python3 - "$TRUTH" <<'PY'
import csv, sys
seen = set()
for row in csv.DictReader(open(sys.argv[1], newline="", encoding="utf-8")):
    if row.get("system") != "BeiDou":
        continue
    prn = int(row["prn"])
    if prn not in seen:
        seen.add(prn)
        print(prn)
PY
)

if [ "${#PRNS[@]}" -eq 0 ]; then
  echo "no BeiDou satellites in $TRUTH" >&2
  exit 1
fi

CONF="$OUT/bds.conf"
{
  echo "[GNSS-SDR]"
  echo "GNSS-SDR.internal_fs_sps=$FS"
  echo
  echo "SignalSource.implementation=File_Signal_Source"
  echo "SignalSource.filename=$IQ"
  echo "SignalSource.item_type=ishort"
  echo "SignalSource.sampling_frequency=$FS"
  echo "SignalSource.samples=0"
  echo "SignalSource.repeat=false"
  echo "SignalSource.enable_throttle_control=false"
  echo
  echo "SignalConditioner.implementation=Signal_Conditioner"
  echo "DataTypeAdapter.implementation=Ishort_To_Complex"
  echo "InputFilter.implementation=Pass_Through"
  echo "InputFilter.input_item_type=gr_complex"
  echo "InputFilter.output_item_type=gr_complex"
  echo "Resampler.implementation=Pass_Through"
  echo "Resampler.item_type=gr_complex"
  echo "Resampler.sample_freq_in=$FS"
  echo "Resampler.sample_freq_out=$FS"
  echo
  echo "Channels_B1.count=${#PRNS[@]}"
  echo "Channels.in_acquisition=1"
  echo "Channel.signal=B1"
  for i in "${!PRNS[@]}"; do
    echo "Channel$i.satellite=${PRNS[$i]}"
  done
  echo
  echo "Acquisition_B1.implementation=BEIDOU_B1I_PCPS_Acquisition"
  echo "Acquisition_B1.item_type=gr_complex"
  echo "Acquisition_B1.coherent_integration_time_ms=2"
  echo "Acquisition_B1.pfa=0.001"
  echo "Acquisition_B1.doppler_max=10000"
  echo "Acquisition_B1.doppler_step=100"
  echo "Acquisition_B1.dump=false"
  echo "Acquisition_B1.blocking=false"
  echo
  echo "Tracking_B1.implementation=BEIDOU_B1I_DLL_PLL_Tracking"
  echo "Tracking_B1.item_type=gr_complex"
  echo "Tracking_B1.pll_bw_hz=25.0"
  echo "Tracking_B1.dll_bw_hz=2.5"
echo "Tracking_B1.extend_correlation_symbols=20"
  echo "Tracking_B1.dump=false"
  echo
  echo "TelemetryDecoder_B1.implementation=BEIDOU_B1I_Telemetry_Decoder"
  echo "TelemetryDecoder_B1.dump=false"
  echo
  echo "Observables.implementation=Hybrid_Observables"
  echo "Observables.dump=false"
  echo
  echo "PVT.implementation=RTKLIB_PVT"
  echo "PVT.positioning_mode=Single"
  echo "PVT.iono_model=Broadcast"
  echo "PVT.trop_model=Saastamoinen"
  echo "PVT.output_rate_ms=500"
  echo "PVT.display_rate_ms=1000"
  echo "PVT.nmea_dump_filename=pvt.nmea"
  echo "PVT.flag_nmea_tty_port=false"
  echo "PVT.flag_rtcm_server=false"
  echo "PVT.flag_rtcm_tty_port=false"
  echo "PVT.dump=true"
  echo "PVT.dump_filename=pvt"
  echo "PVT.rinex_output_enabled=true"
} > "$CONF"

echo "B1I: ${#PRNS[@]} satellites ${PRNS[*]}"
cd "$OUT"
exec gnss-sdr --config_file=bds.conf
