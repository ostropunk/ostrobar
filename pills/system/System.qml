pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io
import qs.elements

// The computer's load for the system pill. Always (every `interval` s, plain file reads, no
// processes): CPU % from /proc/stat, RAM from /proc/meminfo, the CPU's temperature from hwmon.
// Only while a card is open (`detailed`): per-core use, the NVMe and GPU temperatures, the GPU
// (nvidia-smi, one process running while open; else the kernel's gpu_busy_percent), the top
// processes (top, every other tick) and the bar's own RAM (PSS) and CPU.
//
//   qs -p ~/.config/quickshell/ostrobar ipc call system get     (one line: cpu, ram, temp)
Singleton {
    id: root

    // seconds between readings: the "interval" setting (read here, not handed over by the pill)
    readonly property int interval: Math.max(1, Config.settingsOf("system").interval ?? 2)
    readonly property bool detailed: Seen.any("system.card")     // a card open (SystemPill's SeenBy)

    // ── now ──
    property real cpu: 0                     // %, all cores
    property var cores: []                   // % per core
    property real memTotal: 0                // bytes
    property real memUsed: 0                 // total − available
    property real swapTotal: 0
    property real swapUsed: 0
    readonly property real ram: memTotal > 0 ? memUsed / memTotal * 100 : 0
    property real cpuTemp: NaN               // °C
    property var disks: []                   // [{ name, temp }] (NVMe)
    property var gpu: null                   // { name, load, temp, memUsed, memTotal } (MiB)
    property var top: []                     // [{ pid, name, cpu, mem }] (mem in MiB)
    property real barRam: 0                  // bytes (PSS)
    property real barCpu: 0                  // %
    // the last two minutes, for the graphs
    property var cpuHistory: []
    property var ramHistory: []
    readonly property int historyLength: Math.round(120 / Math.max(1, interval))

    // ── sensors, found by name (hwmon numbers change between boots) ──
    property string cpuTempPath: ""
    property var diskTempPaths: []
    property string gpuBusyPath: ""          // AMD / Intel: …/device/gpu_busy_percent
    property bool hasNvidia: false
    Process {
        id: scan
        running: true
        command: ["sh", "-c", "for h in /sys/class/hwmon/hwmon*; do echo \"$h $(cat $h/name 2>/dev/null)\"; done; "
                            + "ls /sys/class/drm/card*/device/gpu_busy_percent 2>/dev/null | sed 's/^/gpu /'; "
                            + "command -v nvidia-smi >/dev/null && echo nvidia"]
        stdout: StdioCollector {
            onStreamFinished: {
                const disks = [];
                for (const line of text.split("\n")) {
                    const [a, b] = line.split(" ");
                    if (a === "nvidia") root.hasNvidia = true;
                    else if (a === "gpu" && b && !root.gpuBusyPath) root.gpuBusyPath = b;
                    else if (b === "k10temp" || b === "coretemp" || b === "zenpower") root.cpuTempPath = a + "/temp1_input";
                    else if (b === "nvme") disks.push(a + "/temp1_input");
                }
                root.diskTempPaths = disks;
            }
        }
    }

    // ── reading ──
    property var lastCpu: null               // [busy, total] per line of /proc/stat
    property real lastSelf: 0                // the bar's utime + stime (ticks)
    property real lastTick: 0
    function readText(view) { view.reload(); view.waitForJob(); return view.text() }
    FileView { id: statFile; path: "/proc/stat"; blockLoading: true }
    FileView { id: memFile; path: "/proc/meminfo"; blockLoading: true }
    FileView { id: tempFile; path: root.cpuTempPath; blockLoading: true; printErrors: false }
    FileView { id: selfStat; path: "/proc/self/stat"; blockLoading: true }
    FileView { id: selfMem; path: "/proc/self/smaps_rollup"; blockLoading: true }
    FileView { id: gpuBusy; path: root.gpuBusyPath; blockLoading: true; printErrors: false }

    function sample() {
        const now = Date.now();
        // CPU: busy / total since the last read, per line (cpu, cpu0, cpu1 …)
        const lines = readText(statFile).split("\n").filter(l => /^cpu\d*\s/.test(l));
        const counts = lines.map(l => {
            const v = l.trim().split(/\s+/).slice(1).map(Number);
            const idle = v[3] + (v[4] || 0), total = v.slice(0, 8).reduce((a, b) => a + b, 0);
            return [total - idle, total];
        });
        if (lastCpu && lastCpu.length === counts.length) {
            const pct = counts.map((c, i) => {
                const dt = c[1] - lastCpu[i][1];
                return dt > 0 ? Math.max(0, Math.min(100, (c[0] - lastCpu[i][0]) / dt * 100)) : 0;
            });
            cpu = pct[0];
            if (detailed) cores = pct.slice(1);     // the card's bars: only while it's open
            cpuHistory = cpuHistory.concat([cpu]).slice(-historyLength);
        }
        lastCpu = counts;
        // RAM
        const m = {};
        for (const l of readText(memFile).split("\n")) {
            const r = /^(\w+):\s+(\d+)/.exec(l);
            if (r) m[r[1]] = +r[2] * 1024;
        }
        memTotal = m.MemTotal || 0;
        memUsed = memTotal - (m.MemAvailable || 0);
        swapTotal = m.SwapTotal || 0;
        swapUsed = swapTotal - (m.SwapFree || 0);
        ramHistory = ramHistory.concat([ram]).slice(-historyLength);
        // the CPU's temperature
        if (cpuTempPath) { const t = parseInt(readText(tempFile)); cpuTemp = isNaN(t) ? NaN : t / 1000 }
        if (detailed) sampleDetails(now);
        lastTick = now;
    }
    function sampleDetails(now) {
        disks = diskTempPaths.map((p, i) => {
            diskView.path = p;
            const t = parseInt(readText(diskView));
            return { name: "NVMe " + (i + 1), temp: isNaN(t) ? NaN : t / 1000 };
        });
        // the bar itself: PSS, and CPU since the last tick (ticks of 1/100 s)
        const pss = /^Pss:\s+(\d+)/m.exec(readText(selfMem));
        barRam = pss ? +pss[1] * 1024 : 0;
        const st = readText(selfStat);
        const f = st.slice(st.lastIndexOf(")") + 2).split(" ");     // after "(qs) ": field 3 is f[0]
        const ticks = +f[11] + +f[12];                                // utime, stime
        if (lastSelf > 0 && lastTick > 0) barCpu = Math.max(0, (ticks - lastSelf) / 100 / ((now - lastTick) / 1000) * 100);
        lastSelf = ticks;
        if (!hasNvidia && gpuBusyPath) {
            const b = parseInt(readText(gpuBusy));
            gpu = { name: "GPU", load: isNaN(b) ? NaN : b, temp: NaN, memUsed: NaN, memTotal: NaN };
        }
        topTick = !topTick;
        if (topTick && !topProc.running) topProc.running = true;
    }
    FileView { id: diskView; blockLoading: true; printErrors: false }

    Timer {
        // while a system pill is seen (on a bar or open; the bar may hide them all for room: Seen.qml)
        interval: root.interval * 1000; repeat: true; running: Seen.any("system"); triggeredOnStart: true
        onTriggered: root.sample()
    }
    // opening a card: the details at once, not at the next tick
    onDetailedChanged: if (detailed) { lastSelf = 0; sample() } else { top = []; gpu = null }

    // ── the GPU (NVIDIA): one nvidia-smi printing every interval, only while a card is open ──
    Process {
        id: nvidia
        running: root.hasNvidia && root.detailed
        command: ["nvidia-smi", "--query-gpu=name,utilization.gpu,temperature.gpu,memory.used,memory.total",
                  "--format=csv,noheader,nounits", "-lms", String(root.interval * 1000)]
        stdout: SplitParser {
            onRead: line => {
                const v = line.split(",").map(s => s.trim());
                if (v.length >= 5) root.gpu = { name: v[0].replace(/^NVIDIA (GeForce )?/, ""), load: +v[1], temp: +v[2], memUsed: +v[3], memTotal: +v[4] };
            }
        }
    }

    // ── the top processes by CPU (top's second frame: the first one counts since each start) ──
    property bool topTick: false
    Process {
        id: topProc
        environment: ({ LC_ALL: "C" })
        command: ["sh", "-c", "top -b -n 2 -d 0.5 -o %CPU -w 512 -e m | awk '/^top -/{n++} n==2 && $1 ~ /^[0-9]+$/' | head -n 5"]
        stdout: StdioCollector {
            onStreamFinished: {
                root.top = text.split("\n").filter(l => l.trim()).map(l => {
                    const c = l.trim().split(/\s+/);
                    // PID USER PR NI VIRT RES SHR S %CPU %MEM TIME+ COMMAND
                    const res = c[5], mem = /g$/.test(res) ? parseFloat(res) * 1024 : parseFloat(res);
                    return { pid: +c[0], name: c.slice(11).join(" "), cpu: +c[8], mem };     // cpu: % of one core, as in top
                });
            }
        }
    }

    IpcHandler {
        target: "system"
        function get(): string {
            return `cpu ${root.cpu.toFixed(0)}% · ram ${root.ram.toFixed(0)}% (${(root.memUsed / 2 ** 30).toFixed(1)} GiB)`
                 + (isNaN(root.cpuTemp) ? "" : ` · ${Units.temp(root.cpuTemp, null, true)}`);
        }
    }
}
