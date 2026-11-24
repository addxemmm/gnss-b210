# GNSS Probe（Android 调试探针）

本地 GNSS 接收机测试 App，用于验证自研 B210 发射的 GPS / Galileo / BeiDou 信号。

## 功能

- 自动识别当前可见星座：GPS、Galileo、BeiDou、GLONASS、QZSS、SBAS、NavIC。
- 实时显示每颗卫星：
  - 系统、PRN/SVID
  - C/N0
  - 仰角、方位角
  - 载波频点（Android 8+）
  - 是否参与定位、是否有星历/历书
- 实时显示定位：
  - 纬度、经度、高度
  - 水平/垂直精度
  - 速度、航向
  - 可见/参与卫星数
- 时间：
  - NMEA GGA/RMC 解出的接收机 UTC
  - Location 时间
  - 本机本地时间
- NMEA 实时窗口（最近 40 行）。
- 保存 JSON 快照和 NMEA 文本到：

```text
/sdcard/Android/data/com.addx.gnssprobe/files/snapshots/
```

## 构建

需要 Android SDK（本机默认路径）：

```powershell
$env:ANDROID_HOME="$env:LOCALAPPDATA\Android\Sdk"
$env:ANDROID_SDK_ROOT=$env:ANDROID_HOME
& "$env:USERPROFILE\.gradle\wrapper\dists\gradle-8.12-all\ejduaidbjup3bmmkhw3rie4zb\gradle-8.12\bin\gradle.bat" `
  -p gnss-b210\android-gnss-probe assembleDebug
```

APK：

```text
gnss-b210/android-gnss-probe/app/build/outputs/apk/debug/app-debug.apk
```

## 安装

```powershell
adb install -r gnss-b210\android-gnss-probe\app\build\outputs\apk\debug\app-debug.apk
adb shell pm grant com.addx.gnssprobe android.permission.ACCESS_FINE_LOCATION
adb shell pm grant com.addx.gnssprobe android.permission.ACCESS_COARSE_LOCATION
adb shell am start -n com.addx.gnssprobe/.MainActivity
```

小米/MIUI 如果提示 `INSTALL_FAILED_USER_RESTRICTED`：

```powershell
adb shell settings put global install_non_market_apps 1
adb shell settings put secure install_non_market_apps 1
adb shell settings put global adb_install_need_confirm 0
adb install -r <apk>
```

## 调试取数

保存快照后，从电脑拉取：

```powershell
adb pull /sdcard/Android/data/com.addx.gnssprobe/files/snapshots ./snapshots
```

JSON 包含位置、时间、卫星列表、NMEA；适合对比 Web 任务台的仿真时间、卫星数和定位结果。

## 注意

- App 只读取 Android GNSS HAL 的输出，不修改定位、不注入 mock location。
- 信号测试前请在系统设置中开启位置、关闭网络辅助（飞行模式），并使用 GPS-only / 单系统信号。
- 若 GNSS 引擎在清 aiding 后不出星，重启手机再试。
