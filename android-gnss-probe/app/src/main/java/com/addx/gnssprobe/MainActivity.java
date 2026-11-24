package com.addx.gnssprobe;

import android.Manifest;
import android.app.Activity;
import android.content.pm.PackageManager;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.location.GnssStatus;
import android.location.Location;
import android.location.LocationListener;
import android.location.LocationManager;
import android.location.OnNmeaMessageListener;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.File;
import java.io.FileWriter;
import java.text.SimpleDateFormat;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.Date;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.TimeZone;

public class MainActivity extends Activity {
    private static final int REQ_LOCATION = 42;
    private static final int BG = 0xFF07111F;
    private static final int CARD = 0xFF0E1A2B;
    private static final int TEXT = 0xFFE8F1FF;
    private static final int MUTED = 0xFF8FA3BF;
    private static final int ACCENT = 0xFF22D3EE;
    private static final int GOOD = 0xFF4ADE80;
    private static final int WARN = 0xFFFBBF24;
    private static final int BAD = 0xFFF87171;

    private LocationManager locationManager;
    private final Handler ui = new Handler(Looper.getMainLooper());
    private boolean running;
    private boolean wantRunning = true;

    private TextView statusView;
    private TextView positionView;
    private TextView timeView;
    private TextView constellationView;
    private TextView satHeaderView;
    private LinearLayout satList;
    private TextView nmeaView;
    private TextView fileView;
    private Button startButton;

    private final List<Sat> sats = new ArrayList<>();
    private int fixSatellites = 0;
    private int fixType = 0;
    private int visibleCount = 0;
    private long lastStatusMs = 0;
    private Location lastLocation;

    private String lastGgaTime = "";
    private String lastRmcDate = "";
    private String lastNmeaUtc = "";
    private String lastNmeaType = "";
    private final List<String> nmeaLines = new ArrayList<>();

    private static final class Sat {
        String system;
        int svid;
        float cn0;
        float el;
        float az;
        float freqMhz;
        boolean used;
        boolean eph;
        boolean alm;
    }

    private final LocationListener locationListener = new LocationListener() {
        @Override
        public void onLocationChanged(Location location) {
            lastLocation = location;
            render();
        }

        @Override
        public void onStatusChanged(String provider, int status, Bundle extras) {}

        @Override
        public void onProviderEnabled(String provider) {
            render();
        }

        @Override
        public void onProviderDisabled(String provider) {
            render();
        }
    };

    private final GnssStatus.Callback gnssCallback = new GnssStatus.Callback() {
        @Override
        public void onStarted() {
            if (statusView != null) statusView.setText("GNSS 已启动，等待卫星…");
        }

        @Override
        public void onStopped() {
            if (statusView != null) statusView.setText("GNSS 已停止");
        }

        @Override
        public void onFirstFix(int ttffMillis) {
            if (statusView != null) statusView.setText("首次定位 TTFF " + ttffMillis + " ms");
        }

        @Override
        public void onSatelliteStatusChanged(GnssStatus status) {
            updateSatellites(status);
            render();
        }
    };

    private final OnNmeaMessageListener nmeaListener = new OnNmeaMessageListener() {
        @Override
        public void onNmeaMessage(String message, long timestamp) {
            if (message == null) return;
            synchronized (nmeaLines) {
                nmeaLines.add(message.trim());
                while (nmeaLines.size() > 120) nmeaLines.remove(0);
                parseNmea(message.trim());
            }
            render();
        }
    };

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        getWindow().setStatusBarColor(BG);
        getWindow().setNavigationBarColor(BG);
        buildUi();
        if (!hasPermission()) {
            requestPermissions(new String[]{
                    Manifest.permission.ACCESS_FINE_LOCATION,
                    Manifest.permission.ACCESS_COARSE_LOCATION
            }, REQ_LOCATION);
        } else {
            startGnss();
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        if (wantRunning && hasPermission() && !running) startGnss();
    }

    @Override
    protected void onPause() {
        super.onPause();
        if (running) stopGnss(false);
    }

    @Override
    public void onRequestPermissionsResult(int requestCode, String[] permissions, int[] grantResults) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults);
        if (requestCode == REQ_LOCATION) {
            if (hasPermission()) startGnss();
            else Toast.makeText(this, "需要定位权限才能读取 GNSS", Toast.LENGTH_LONG).show();
        }
    }

    private boolean hasPermission() {
        if (Build.VERSION.SDK_INT < 23) return true;
        return checkSelfPermission(Manifest.permission.ACCESS_FINE_LOCATION) == PackageManager.PERMISSION_GRANTED;
    }

    private void startGnss() {
        if (running) return;
        locationManager = (LocationManager) getSystemService(LOCATION_SERVICE);
        if (locationManager == null) {
            statusView.setText("设备没有 LocationManager");
            return;
        }
        try {
            locationManager.requestLocationUpdates(
                    LocationManager.GPS_PROVIDER, 1000L, 0f, locationListener, Looper.getMainLooper());
            locationManager.registerGnssStatusCallback(gnssCallback, ui);
            locationManager.addNmeaListener(nmeaListener, ui);
            running = true;
            wantRunning = true;
            startButton.setText("停止采集");
            statusView.setText("采集中 · 等待 GNSS fix");
        } catch (SecurityException e) {
            statusView.setText("权限错误: " + e.getMessage());
        }
    }

    private void stopGnss(boolean userAction) {
        if (locationManager != null) {
            try {
                locationManager.removeUpdates(locationListener);
                locationManager.unregisterGnssStatusCallback(gnssCallback);
                locationManager.removeNmeaListener(nmeaListener);
            } catch (Exception ignored) {
            }
        }
        running = false;
        if (userAction) wantRunning = false;
        startButton.setText("开始采集");
        statusView.setText("已停止采集");
    }

    private void buildUi() {
        ScrollView root = new ScrollView(this);
        root.setBackgroundColor(BG);
        LinearLayout body = new LinearLayout(this);
        body.setOrientation(LinearLayout.VERTICAL);
        body.setPadding(dp(16), dp(18), dp(16), dp(28));
        root.addView(body, new ViewGroup.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        TextView title = text("GNSS PROBE", 26, TEXT, true);
        title.setLetterSpacing(0.08f);
        body.addView(title);

        TextView subtitle = text("本机 GNSS 卫星 / 定位 / NMEA 实时探针", 12, MUTED, false);
        subtitle.setPadding(0, dp(2), 0, dp(14));
        body.addView(subtitle);

        startButton = new Button(this);
        startButton.setText("停止采集");
        startButton.setAllCaps(false);
        startButton.setTextColor(BG);
        startButton.setBackgroundColor(ACCENT);
        startButton.setOnClickListener(v -> {
            if (running) stopGnss(true);
            else startGnss();
        });
        body.addView(startButton, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, dp(48)));

        statusView = text("正在启动…", 13, ACCENT, true);
        statusView.setPadding(0, dp(10), 0, dp(10));
        body.addView(statusView);

        positionView = text("—", 13, TEXT, false);
        positionView.setTypeface(Typeface.MONOSPACE);
        positionView.setTextIsSelectable(true);
        body.addView(card("定位结果", positionView));

        timeView = text("—", 13, TEXT, false);
        timeView.setTypeface(Typeface.MONOSPACE);
        timeView.setTextIsSelectable(true);
        body.addView(card("时间 / 信号质量", timeView));

        constellationView = text("—", 13, TEXT, false);
        constellationView.setTypeface(Typeface.MONOSPACE);
        body.addView(card("星座识别", constellationView));

        satHeaderView = text("", 12, MUTED, false);
        satHeaderView.setTypeface(Typeface.MONOSPACE);
        satList = new LinearLayout(this);
        satList.setOrientation(LinearLayout.VERTICAL);
        LinearLayout satCardBody = new LinearLayout(this);
        satCardBody.setOrientation(LinearLayout.VERTICAL);
        satCardBody.addView(satHeaderView);
        satCardBody.addView(satList);
        body.addView(card("卫星列表", satCardBody));

        nmeaView = text("—", 10, MUTED, false);
        nmeaView.setTypeface(Typeface.MONOSPACE);
        nmeaView.setTextIsSelectable(true);
        nmeaView.setMaxLines(40);
        body.addView(card("NMEA 输出", nmeaView));

        LinearLayout actions = new LinearLayout(this);
        actions.setOrientation(LinearLayout.HORIZONTAL);
        Button snapshot = new Button(this);
        snapshot.setText("保存快照");
        snapshot.setAllCaps(false);
        snapshot.setOnClickListener(v -> saveSnapshot());
        Button export = new Button(this);
        export.setText("导出 NMEA");
        export.setAllCaps(false);
        export.setOnClickListener(v -> exportNmea());
        actions.addView(snapshot, new LinearLayout.LayoutParams(0, dp(44), 1f));
        actions.addView(export, new LinearLayout.LayoutParams(0, dp(44), 1f));
        body.addView(actions);

        fileView = text("", 10, MUTED, false);
        fileView.setPadding(0, dp(8), 0, 0);
        fileView.setTextIsSelectable(true);
        body.addView(fileView);

        setContentView(root);
    }

    private LinearLayout card(String title, View content) {
        LinearLayout card = new LinearLayout(this);
        card.setOrientation(LinearLayout.VERTICAL);
        card.setPadding(dp(14), dp(12), dp(14), dp(12));
        GradientDrawable bg = new GradientDrawable();
        bg.setColor(CARD);
        bg.setCornerRadius(dp(16));
        bg.setStroke(1, 0xFF1B2B42);
        card.setBackground(bg);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.topMargin = dp(10);
        card.setLayoutParams(lp);
        TextView heading = text(title, 11, MUTED, true);
        heading.setLetterSpacing(0.1f);
        card.addView(heading);
        card.addView(content);
        return card;
    }

    private TextView text(String value, int sp, int color, boolean bold) {
        TextView view = new TextView(this);
        view.setText(value);
        view.setTextSize(TypedValue.COMPLEX_UNIT_SP, sp);
        view.setTextColor(color);
        if (bold) view.setTypeface(Typeface.DEFAULT_BOLD);
        view.setLineSpacing(0f, 1.15f);
        return view;
    }

    private int dp(int value) {
        return (int) (value * getResources().getDisplayMetrics().density + 0.5f);
    }

    private void updateSatellites(GnssStatus status) {
        List<Sat> parsed = new ArrayList<>();
        int visible = status.getSatelliteCount();
        int used = 0;
        for (int i = 0; i < visible; i++) {
            Sat sat = new Sat();
            int type = status.getConstellationType(i);
            sat.system = systemName(type);
            sat.svid = status.getSvid(i);
            sat.cn0 = status.getCn0DbHz(i);
            sat.el = status.getElevationDegrees(i);
            sat.az = status.getAzimuthDegrees(i);
            sat.used = status.usedInFix(i);
            sat.eph = status.hasEphemerisData(i);
            sat.alm = status.hasAlmanacData(i);
            if (Build.VERSION.SDK_INT >= 26 && status.hasCarrierFrequencyHz(i)) {
                sat.freqMhz = status.getCarrierFrequencyHz(i) / 1_000_000f;
            }
            if (sat.used) used++;
            parsed.add(sat);
        }
        parsed.sort(Comparator
                .comparing((Sat s) -> !s.used)
                .thenComparing(s -> s.system)
                .thenComparingInt(s -> s.svid));
        sats.clear();
        sats.addAll(parsed);
        visibleCount = visible;
        fixSatellites = used;
        fixType = statusUsedFix(status);
        lastStatusMs = System.currentTimeMillis();
    }

    private int statusUsedFix(GnssStatus status) {
        // GnssStatus has no direct fix type; derive from used satellites.
        int n = 0;
        for (int i = 0; i < status.getSatelliteCount(); i++) {
            if (status.usedInFix(i)) n++;
        }
        return n >= 4 ? 3 : (n >= 3 ? 2 : 0);
    }

    private String systemName(int type) {
        switch (type) {
            case GnssStatus.CONSTELLATION_GPS: return "GPS";
            case GnssStatus.CONSTELLATION_GALILEO: return "GAL";
            case GnssStatus.CONSTELLATION_BEIDOU: return "BDS";
            case GnssStatus.CONSTELLATION_GLONASS: return "GLO";
            case GnssStatus.CONSTELLATION_QZSS: return "QZS";
            case GnssStatus.CONSTELLATION_SBAS: return "SBA";
            case GnssStatus.CONSTELLATION_IRNSS: return "NAV";
            default: return "UNK";
        }
    }

    private void parseNmea(String line) {
        String body = line;
        int star = body.indexOf('*');
        if (star >= 0) body = body.substring(0, star);
        String[] f = body.split(",", -1);
        if (f.length < 3) return;
        String type = f[0];
        if (type.endsWith("GGA") && f.length >= 10) {
            if (!f[1].isEmpty()) lastGgaTime = f[1];
            if (!f[9].isEmpty()) {
                lastNmeaType = type;
            }
            if (!lastGgaTime.isEmpty()) {
                lastNmeaUtc = nmeaUtc(lastRmcDate, lastGgaTime);
            }
        } else if (type.endsWith("RMC") && f.length >= 10) {
            if (!f[1].isEmpty()) lastGgaTime = f[1];
            if (!f[9].isEmpty()) lastRmcDate = f[9];
            if (!f[2].isEmpty()) lastNmeaType = type;
            if (!lastGgaTime.isEmpty()) {
                lastNmeaUtc = nmeaUtc(lastRmcDate, lastGgaTime);
            }
        }
    }

    private String nmeaUtc(String date, String time) {
        if (time == null || time.isEmpty()) return "";
        String clean = time;
        int dot = clean.indexOf('.');
        String hhmmss = dot >= 0 ? clean.substring(0, dot) : clean;
        if (hhmmss.length() < 6) return "";
        String day = "01", month = "01", year = "2026";
        if (date != null && date.length() >= 6) {
            day = date.substring(0, 2);
            month = date.substring(2, 4);
            year = "20" + date.substring(4, 6);
        }
        return year + "-" + month + "-" + day + " " +
                hhmmss.substring(0, 2) + ":" + hhmmss.substring(2, 4) + ":" + hhmmss.substring(4, 6) + " UTC";
    }

    private void render() {
        if (positionView == null) return;
        int used = fixSatellites;
        int visible = Math.max(visibleCount, sats.size());
        String state;
        int color;
        if (used >= 4) {
            state = "3D FIX";
            color = GOOD;
        } else if (used >= 3) {
            state = "2D FIX";
            color = WARN;
        } else if (visible > 0) {
            state = "可见卫星，未参与定位";
            color = WARN;
        } else {
            state = "无卫星";
            color = BAD;
        }
        if (statusView != null) {
            statusView.setText((running ? "● " : "○ ") + state +
                    "  ·  可见 " + visible + " / 参与 " + used);
            statusView.setTextColor(color);
        }

        String pos = "";
        if (lastLocation != null) {
            pos += String.format(Locale.US, "纬度    %.7f\n经度    %.7f\n高度    %.1f m\n",
                    lastLocation.getLatitude(), lastLocation.getLongitude(), lastLocation.getAltitude());
            if (lastLocation.hasAccuracy()) {
                pos += String.format(Locale.US, "水平精度 %.1f m\n", lastLocation.getAccuracy());
            }
            if (Build.VERSION.SDK_INT >= 26 && lastLocation.hasVerticalAccuracy()) {
                pos += String.format(Locale.US, "垂直精度 %.1f m\n", lastLocation.getVerticalAccuracyMeters());
            }
            if (lastLocation.hasSpeed()) {
                pos += String.format(Locale.US, "速度    %.2f m/s (%.1f km/h)\n",
                        lastLocation.getSpeed(), lastLocation.getSpeed() * 3.6);
            }
            if (lastLocation.hasBearing()) {
                pos += String.format(Locale.US, "航向    %.0f°\n", lastLocation.getBearing());
            }
            pos += "Provider " + lastLocation.getProvider();
        } else {
            pos = "还没有 Location 输出。\n请确认：位置开关、GPS provider、权限。";
        }
        positionView.setText(pos);

        String time = "";
        time += "接收机 UTC (NMEA)  " + (lastNmeaUtc.isEmpty() ? "—" : lastNmeaUtc) + "\n";
        if (lastLocation != null) {
            time += "接收机 UTC (Location) " + formatUtc(lastLocation.getTime()) + "\n";
        }
        time += "设备本地 " + formatLocal(System.currentTimeMillis()) + "\n";
        time += "可见/参与 " + visible + " / " + used + "\n";
        if (!sats.isEmpty()) {
            float maxCn0 = 0, sum = 0;
            for (Sat s : sats) {
                maxCn0 = Math.max(maxCn0, s.cn0);
                sum += s.cn0;
            }
            time += String.format(Locale.US, "C/N0 最大 %.1f  平均 %.1f dB-Hz\n",
                    maxCn0, sum / sats.size());
        }
        time += "NMEA " + (lastNmeaType.isEmpty() ? "—" : lastNmeaType);
        timeView.setText(time);

        Map<String, int[]> counts = new LinkedHashMap<>();
        for (Sat s : sats) {
            int[] c = counts.get(s.system);
            if (c == null) {
                c = new int[]{0, 0};
                counts.put(s.system, c);
            }
            c[0]++;
            if (s.used) c[1]++;
        }
        StringBuilder cb = new StringBuilder();
        for (Map.Entry<String, int[]> e : counts.entrySet()) {
            cb.append(String.format(Locale.US, "%-4s  可见 %2d  参与 %2d\n",
                    e.getKey(), e.getValue()[0], e.getValue()[1]));
        }
        constellationView.setText(cb.length() == 0 ? "还没有卫星状态" : cb.toString().trim());

        satHeaderView.setText("系统  PRN   C/N0   仰角  方位  频点       状态");
        satList.removeAllViews();
        for (Sat s : sats) {
            String flags = (s.used ? "FIX " : "    ") + (s.eph ? "E" : "-") + (s.alm ? "A" : "-");
            String freq = s.freqMhz > 0 ? String.format(Locale.US, "%7.2f", s.freqMhz) : "      -";
            String line = String.format(Locale.US, "%-4s %3d  %5.1f  %4.0f  %4.0f  %s MHz  %s",
                    s.system, s.svid, s.cn0, s.el, s.az, freq, flags);
            TextView row = text(line, 11, s.used ? GOOD : MUTED, false);
            row.setTypeface(Typeface.MONOSPACE);
            row.setPadding(0, dp(2), 0, dp(2));
            satList.addView(row);
        }

        synchronized (nmeaLines) {
            if (nmeaLines.isEmpty()) {
                nmeaView.setText("还没有 NMEA");
            } else {
                int from = Math.max(0, nmeaLines.size() - 40);
                StringBuilder nb = new StringBuilder();
                for (int i = from; i < nmeaLines.size(); i++) {
                    nb.append(nmeaLines.get(i)).append('\n');
                }
                nmeaView.setText(nb.toString());
            }
        }
    }

    private String formatUtc(long millis) {
        SimpleDateFormat f = new SimpleDateFormat("yyyy-MM-dd HH:mm:ss 'UTC'", Locale.US);
        f.setTimeZone(TimeZone.getTimeZone("UTC"));
        return f.format(new Date(millis));
    }

    private String formatLocal(long millis) {
        SimpleDateFormat f = new SimpleDateFormat("yyyy-MM-dd HH:mm:ss Z", Locale.US);
        return f.format(new Date(millis));
    }

    private void saveSnapshot() {
        try {
            JSONObject root = new JSONObject();
            root.put("captured_at_utc", formatUtc(System.currentTimeMillis()));
            root.put("nmea_utc", lastNmeaUtc);
            root.put("visible", visibleCount);
            root.put("used", fixSatellites);
            if (lastLocation != null) {
                JSONObject loc = new JSONObject();
                loc.put("lat", lastLocation.getLatitude());
                loc.put("lon", lastLocation.getLongitude());
                loc.put("alt_m", lastLocation.getAltitude());
                loc.put("accuracy_m", lastLocation.hasAccuracy() ? lastLocation.getAccuracy() : JSONObject.NULL);
                loc.put("speed_mps", lastLocation.hasSpeed() ? lastLocation.getSpeed() : JSONObject.NULL);
                loc.put("bearing_deg", lastLocation.hasBearing() ? lastLocation.getBearing() : JSONObject.NULL);
                loc.put("time_utc", formatUtc(lastLocation.getTime()));
                root.put("location", loc);
            }
            JSONArray arr = new JSONArray();
            for (Sat s : sats) {
                JSONObject o = new JSONObject();
                o.put("system", s.system);
                o.put("svid", s.svid);
                o.put("cn0_dbhz", s.cn0);
                o.put("elevation_deg", s.el);
                o.put("azimuth_deg", s.az);
                o.put("carrier_mhz", s.freqMhz);
                o.put("used_in_fix", s.used);
                o.put("ephemeris", s.eph);
                o.put("almanac", s.alm);
                arr.put(o);
            }
            root.put("satellites", arr);
            synchronized (nmeaLines) {
                JSONArray nl = new JSONArray();
                for (String line : nmeaLines) nl.put(line);
                root.put("nmea", nl);
            }
            File dir = new File(getExternalFilesDir(null), "snapshots");
            if (!dir.exists()) dir.mkdirs();
            File file = new File(dir, "gnss_" + fileStamp() + ".json");
            FileWriter writer = new FileWriter(file);
            writer.write(root.toString(2));
            writer.close();
            fileView.setText("已保存：\n" + file.getAbsolutePath());
            Toast.makeText(this, "快照已保存", Toast.LENGTH_SHORT).show();
        } catch (Exception e) {
            Toast.makeText(this, "保存失败: " + e.getMessage(), Toast.LENGTH_LONG).show();
        }
    }

    private void exportNmea() {
        try {
            File dir = new File(getExternalFilesDir(null), "snapshots");
            if (!dir.exists()) dir.mkdirs();
            File file = new File(dir, "nmea_" + fileStamp() + ".txt");
            FileWriter writer = new FileWriter(file);
            synchronized (nmeaLines) {
                for (String line : nmeaLines) writer.write(line + "\n");
            }
            writer.close();
            fileView.setText("已导出：\n" + file.getAbsolutePath());
            Toast.makeText(this, "NMEA 已导出", Toast.LENGTH_SHORT).show();
        } catch (Exception e) {
            Toast.makeText(this, "导出失败: " + e.getMessage(), Toast.LENGTH_LONG).show();
        }
    }

    private String fileStamp() {
        SimpleDateFormat f = new SimpleDateFormat("yyyyMMdd_HHmmss", Locale.US);
        return f.format(new Date());
    }
}
