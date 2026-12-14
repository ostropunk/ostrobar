import QtQuick
import qs.elements
import qs.pills.system

// SystemPill: the computer's load. In the bar: CPU % and RAM % (`show`; the CPU's number turns
// yellow / red when it's busy or hot). Hover: CPU with a graph of the last two minutes and a bar
// per core, its temperature; RAM and swap; the GPU; the NVMe temperatures; the top processes; the
// bar's own RAM and CPU. Click pins the card. The reading is System.qml: the card's details are
// read only while it's open.
CardPill {
    id: root
    SeenBy { key: "system"; on: root.seen }     // (its backend polls while one is seen)
    accessibleName: Language.t("system.system")      // for screen readers

    // ── settings: defaults in SystemConfig.json, your own in config.json ──
    property var show: ["cpu", "ram"]       // in the bar: any of "cpu", "ram", "temp"
    property int interval: 2                 // seconds between readings
    onIntervalChanged: System.interval = Math.max(1, interval)
    Component.onCompleted: System.interval = Math.max(1, interval)

    // the details only while a card is open (each open card counts)
    property bool counted: false
    onOpenChanged: {
        if (open && !counted) { System.detailed += 1; counted = true }
        else if (!open && counted) { System.detailed -= 1; counted = false }
    }
    Component.onDestruction: if (counted) System.detailed -= 1

    function hot(t) { return t >= 85 ? Theme.error : t >= 75 ? Theme.warning : Theme.text }
    function busy(p) { return p >= 90 ? Theme.warning : Theme.text }
    function gib(bytes) { return Units.number(bytes / 2 ** 30, 1) }
    function deg(t) { return Units.temp(t, root.units, true) }   // °C or °F (config.json's "units")
    readonly property color cpuColor: !isNaN(System.cpuTemp) && System.cpuTemp >= 75 ? hot(System.cpuTemp) : busy(System.cpu)

    // ── in the bar ──
    tabInset: Theme.px(10)
    tab: TabRow {
        spacing: Theme.space(1.5)
        Repeater {
            model: root.compact ? root.show.slice(0, 1) : root.show     // compact: the first one
            TabRow {
                required property string modelData
                anchors.verticalCenter: parent.verticalCenter
                spacing: Theme.space(1)
                visible: modelData !== "temp" || !isNaN(System.cpuTemp)
                Glyph {
                    anchors.verticalCenter: parent.verticalCenter
                    text: Theme.icon(modelData === "ram" ? "memory" : modelData === "temp" ? "temperature" : "cpu")
                    color: Theme.textDim
                }
                Glyph {
                    anchors.verticalCenter: parent.verticalCenter
                    text: modelData === "ram" ? Units.percent(System.ram)
                        : modelData === "temp" ? root.deg(System.cpuTemp)
                        : Units.percent(System.cpu)
                    steadyDigits: true      // (every few seconds: the pills beside it stay put)
                    color: modelData === "ram" ? root.busy(System.ram)
                         : modelData === "temp" ? root.hot(System.cpuTemp) : root.cpuColor
                }
            }
        }
    }

    // a line graph of 0–100 values, newest on the right
    component Graph: Canvas {
        property var values: []
        property color line: Theme.accent
        height: Theme.px(34)
        // painted only while the card is open (the card exists closed too: no work for nobody)
        onValuesChanged: if (root.open) requestPaint()
        onLineChanged: if (root.open) requestPaint()
        Connections { target: root; function onOpenChanged() { if (root.open) requestPaint() } }
        onPaint: {
            const ctx = getContext("2d");
            ctx.reset();
            const n = Math.max(2, System.historyLength), v = values, w = width, h = height;
            ctx.fillStyle = Theme.bgRaised;          // the graph's ground: it reads as a chart even when flat
            ctx.fillRect(0, 0, w, h);
            if (v.length < 2) return;
            const x = i => w - (v.length - 1 - i) * (w / (n - 1));
            const y = p => h - 1 - Math.max(0, Math.min(100, p)) / 100 * (h - 2);
            ctx.beginPath();
            ctx.moveTo(x(0), h);
            for (let i = 0; i < v.length; i++) ctx.lineTo(x(i), y(v[i]));
            ctx.lineTo(x(v.length - 1), h);
            ctx.closePath();
            ctx.fillStyle = Qt.rgba(line.r, line.g, line.b, 0.18);
            ctx.fill();
            ctx.beginPath();
            for (let i = 0; i < v.length; i++) i ? ctx.lineTo(x(i), y(v[i])) : ctx.moveTo(x(i), y(v[i]));
            ctx.strokeStyle = line;
            ctx.lineWidth = 1.5;
            ctx.stroke();
        }
    }
    component Small: Text {
        color: Theme.textSoft
        font.family: Theme.font; font.pixelSize: Theme.fs("small")
    }
    component Big: Text {
        color: Theme.text
        font.family: Theme.font; font.pixelSize: Theme.fs("medium"); font.bold: true
    }

    peekWidth: Theme.card("S")
    peekHeight: peek ? peek.bodyBottom + Theme.px(12) : Theme.px(300)
    peekView: Component { Item {
        readonly property real bodyBottom: body.y + body.height     // (the pill's size from it)
        width: root.peekWidth; height: root.peekHeight
        CardHeading {   // beside the box's tabs, centred on them
            pill: root
            text: Language.t("system.system")
        }

        CardList {   // CPU, RAM, disk, processes, ↑/↓ (elements/CardNavigation.js)
            id: body
            x: Theme.px(16); y: Theme.px(36)
            width: parent.width - Theme.px(32)
            spacing: Theme.space(1.5)

            // CPU (each part a stop of its own, said in words: ↓ through the card)
            Item {
                readonly property bool navStop: visible; readonly property bool a11ySpeaks: true
                Accessible.role: Accessible.StaticText; Accessible.ignored: !visible
                Accessible.name: "CPU " + Language.t("system.percent", { value: Math.round(System.cpu) }) + (isNaN(System.cpuTemp) ? "" : ", " + root.deg(System.cpuTemp))
                width: parent.width; height: Theme.px(20)
                Big { text: Theme.icon("cpu") + "  CPU  " + Units.percent(System.cpu); color: root.cpuColor; anchors.verticalCenter: parent.verticalCenter }
                Small {
                    anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter
                    text: Theme.icon("temperature") + " " + root.deg(System.cpuTemp)
                    color: isNaN(System.cpuTemp) ? Theme.textFaint : root.hot(System.cpuTemp)
                }
            }
            Graph { width: parent.width; values: System.cpuHistory; line: Theme.accent }
            Row {   // a bar per core
                width: parent.width; height: Theme.px(16)
                spacing: Theme.space(0.5)
                Repeater {
                    model: System.cores
                    Rectangle {
                        required property real modelData
                        width: (body.width - 2 * (System.cores.length - 1)) / Math.max(1, System.cores.length)
                        height: Theme.px(16); radius: Theme.px(2)
                        color: Theme.bgHigh
                        Rectangle {
                            anchors.bottom: parent.bottom
                            width: parent.width; radius: Theme.px(2)
                            height: Math.max(1, parent.height * modelData / 100)
                            color: modelData >= 90 ? Theme.warning : Theme.accent
                        }
                    }
                }
            }

            Item { width: Theme.px(1); height: Theme.px(4) }
            // RAM
            Item {
                readonly property bool navStop: visible; readonly property bool a11ySpeaks: true
                Accessible.role: Accessible.StaticText; Accessible.ignored: !visible
                Accessible.name: "RAM " + Language.t("system.percent", { value: Math.round(System.ram) }) + ", " + Language.t("system.of_gigabytes", { gib: root.gib(System.memUsed), gib2: root.gib(System.memTotal) })
                    + (System.swapTotal > 0 ? ", swap " + Language.t("system.of_gigabytes", { gib: root.gib(System.swapUsed), gib2: root.gib(System.swapTotal) }) : "")
                width: parent.width; height: Theme.px(20)
                Big { text: Theme.icon("memory") + "  RAM  " + Units.percent(System.ram); color: root.busy(System.ram); anchors.verticalCenter: parent.verticalCenter }
                Small {
                    anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter
                    text: root.gib(System.memUsed) + " / " + Language.t("bar.size_gib", { n: root.gib(System.memTotal) })
                        + (System.swapTotal > 0 ? "  ·  swap " + Language.t("bar.size_gib", { n: root.gib(System.swapUsed) }) : "")
                }
            }
            Graph { width: parent.width; values: System.ramHistory; line: Theme.highlight }

            Item { width: Theme.px(1); height: Theme.px(4) }
            // GPU
            Item {
                visible: System.gpu !== null
                readonly property bool navStop: visible; readonly property bool a11ySpeaks: true
                Accessible.role: Accessible.StaticText; Accessible.ignored: !visible
                Accessible.name: (System.gpu?.name ?? "GPU") + (isNaN(System.gpu?.load) ? "" : ", " + Language.t("system.percent", { value: System.gpu?.load }))
                    + (isNaN(System.gpu?.temp) ? "" : ", " + root.deg(System.gpu?.temp))
                width: parent.width; height: Theme.px(20)
                Big {
                    anchors.verticalCenter: parent.verticalCenter
                    text: Theme.icon("gpu") + "  " + (System.gpu?.name ?? "GPU") + "  " + (isNaN(System.gpu?.load) ? "–" : Units.percent(System.gpu?.load))
                    color: root.busy(System.gpu?.load ?? 0)
                }
                Small {
                    anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter
                    text: [isNaN(System.gpu?.temp) ? "" : Theme.icon("temperature") + " " + root.deg(System.gpu?.temp),
                           isNaN(System.gpu?.memUsed) ? "" : Units.number(System.gpu.memUsed / 1024, 1) + " / " + Language.t("bar.size_gib", { n: Units.number(System.gpu.memTotal / 1024) })]
                          .filter(s => s).join("  ·  ")
                    color: root.hot(System.gpu?.temp ?? 0)
                }
            }
            // disks
            Small {
                visible: System.disks.length > 0
                readonly property bool navStop: visible; readonly property bool a11ySpeaks: true
                Accessible.role: Accessible.StaticText; Accessible.ignored: !visible
                Accessible.name: System.disks.map(d => d.name + " " + root.deg(d.temp)).join(", ")
                text: System.disks.map(d => d.name + " " + root.deg(d.temp)).join("   ·   ")
            }

            Item { width: Theme.px(1); height: Theme.px(4) }
            Heading { text: Language.t("system.processes"); height: Theme.px(18) }
            Repeater {
                model: System.top
                Item {
                    required property var modelData
                    readonly property bool navStop: visible; readonly property bool a11ySpeaks: true
                    Accessible.role: Accessible.StaticText; Accessible.ignored: !visible
                    Accessible.name: modelData.name + ", CPU " + Language.t("system.percent", { value: Units.number(modelData.cpu, 1) }) + ", "
                        + (modelData.mem >= 1024 ? Language.t("system.gigabytes", { mem: Units.number(modelData.mem / 1024, 1) }) : Language.t("system.megabytes", { value: Math.round(modelData.mem) }))
                    width: body.width; height: Theme.px(16)
                    Small { text: modelData.name; color: Theme.text; width: parent.width * 0.55; elide: Text.ElideRight }
                    Small { x: parent.width * 0.58; text: Units.percent(modelData.cpu, 1); color: modelData.cpu >= 50 ? Theme.warning : Theme.textSoft }
                    Small { anchors.right: parent.right; text: Units.mib(modelData.mem) }
                }
            }
            Small {
                visible: System.top.length === 0
                text: Language.t("system.reading"); color: Theme.textFaint
            }

            Item { width: Theme.px(1); height: Theme.px(4) }
            Small {   // the bar itself
                readonly property bool navStop: visible; readonly property bool a11ySpeaks: true
                Accessible.role: Accessible.StaticText; Accessible.ignored: !visible
                Accessible.name: Language.t("system.this_bar_ram_cpu", { value: Language.t("system.megabytes", { value: Math.round(System.barRam / 2 ** 20) }), bar_cpu: Language.t("system.percent", { value: Units.number(System.barCpu, 1) }) }).replace(" · ", ", ")
                color: Theme.textFaint
                text: Language.t("system.this_bar_ram_cpu", { value: Units.mib(System.barRam / 2 ** 20), bar_cpu: Units.percent(System.barCpu, 1) })
            }
        }
    } }
}
