import QtQuick
import QtQuick.Layouts

Item {
    id: sum
    property string tab: "cpu"
    readonly property var c: Mon.cpu
    readonly property var m: Mon.mem
    readonly property var phys: Mon.net.filter(n => n.kind !== "virtual")
    function total(list, k) {
        let s = 0
        for (const x of list) s += x[k] || 0
        return s
    }
    readonly property color pressureColor: m.level === "critical" ? Look.bad : m.level === "warning" ? Look.warn : Look.memColor
    readonly property bool narrow: width < 580

    component Caption: Text {
        color: Look.sub
        font.family: Look.sans
        font.pixelSize: 10
        font.weight: Font.DemiBold
        font.letterSpacing: 0.4
        horizontalAlignment: Text.AlignHCenter
    }

    component Pane: ColumnLayout {
        spacing: 6
    }

    RowLayout {
        anchors.fill: parent
        anchors.margins: sum.narrow ? 10 : 14
        spacing: sum.narrow ? 12 : 22

        Pane {
            visible: sum.tab === "cpu"
            Layout.preferredWidth: sum.narrow ? Math.max(150, Math.round(sum.width * 0.44)) : 170
            Layout.fillHeight: true
            Item { Layout.fillHeight: true }
            Stat { Layout.fillWidth: true; label: "System"; value: Mon.pct(sum.c.system, 2); swatch: Look.sysColor }
            Stat { Layout.fillWidth: true; label: "User"; value: Mon.pct(sum.c.user, 2); swatch: Look.cpuColor }
            Stat { Layout.fillWidth: true; label: "Idle"; value: Mon.pct(sum.c.idle, 2) }
            Stat { visible: !sum.narrow; Layout.fillWidth: true; label: "Speed"; value: Mon.mhz(sum.c.freq) }
            Stat { Layout.fillWidth: true; label: sum.narrow ? "Temp" : "Temperature"; value: sum.c.temp !== null && sum.c.temp !== undefined ? Math.round(sum.c.temp) + " °C" : "—" }
            Item { Layout.fillHeight: true }
        }
        Pane {
            visible: sum.tab === "cpu"
            Layout.fillWidth: true
            Layout.fillHeight: true
            Caption { Layout.fillWidth: true; text: "CPU LOAD" }
            Chart {
                Layout.fillWidth: true
                Layout.fillHeight: true
                max: 100
                stacked: true
                series: [{ key: "cpu.system", color: Look.sysColor }, { key: "cpu.user", color: Look.cpuColor }]
            }
        }
        Pane {
            id: coresPane
            visible: sum.tab === "cpu" && !sum.narrow && (sum.c.cores || []).length > 1
            Layout.fillWidth: true
            Layout.fillHeight: true
            readonly property int n: (sum.c.cores || []).length
            readonly property int rowsN: n > 16 ? 4 : n > 4 ? 2 : 1
            readonly property int colsN: Math.ceil(n / rowsN)
            Caption { Layout.fillWidth: true; text: "CORES" }
            Grid {
                id: coreGrid
                Layout.fillWidth: true
                Layout.fillHeight: true
                columns: coresPane.colsN
                spacing: 3
                Repeater {
                    model: sum.tab === "cpu" && !sum.narrow ? coresPane.n : 0
                    delegate: Chart {
                        required property int index
                        width: (coreGrid.width - (coresPane.colsN - 1) * 3) / coresPane.colsN
                        height: (coreGrid.height - (coresPane.rowsN - 1) * 3) / coresPane.rowsN
                        max: 100
                        rows: 2
                        cols: 2
                        radius: 3
                        samples: 60
                        series: [{ key: "core" + index, color: Look.cpuColor }]
                    }
                }
            }
        }
        Pane {
            visible: sum.tab === "cpu" && !sum.narrow
            Layout.preferredWidth: 170
            Layout.fillHeight: true
            Item { Layout.fillHeight: true }
            Stat { Layout.fillWidth: true; label: "Threads"; value: String(sum.c.threads || 0) }
            Stat { Layout.fillWidth: true; label: "Processes"; value: String(sum.c.procs || Mon.procs.length) }
            Stat { Layout.fillWidth: true; label: "Load"; value: (sum.c.load || [0, 0, 0]).map(v => v.toFixed(2)).join(" ") }
            Stat { Layout.fillWidth: true; label: "Up time"; value: Mon.duration(sum.c.uptime) }
            Item { Layout.fillHeight: true }
        }

        Pane {
            visible: sum.tab === "memory"
            Layout.preferredWidth: sum.narrow ? Math.max(168, Math.round(sum.width * 0.48)) : 220
            Layout.fillHeight: true
            Item { Layout.fillHeight: true }
            Stat { Layout.fillWidth: true; label: sum.narrow ? "Physical" : "Physical Memory"; value: Mon.bytes(sum.m.total, 2) }
            Stat { Layout.fillWidth: true; label: sum.narrow ? "Used" : "Memory Used"; value: Mon.bytes(sum.m.used, 2) }
            Stat { Layout.fillWidth: true; label: sum.narrow ? "Cached" : "Cached Files"; value: Mon.bytes(sum.m.cached, 2) }
            Stat { Layout.fillWidth: true; label: sum.narrow ? "Swap" : "Swap Used"; value: Mon.bytes(sum.m.swap_used, 2) }
            Item { Layout.fillHeight: true }
        }
        Pane {
            visible: sum.tab === "memory"
            Layout.fillWidth: true
            Layout.fillHeight: true
            Caption { Layout.fillWidth: true; text: "MEMORY PRESSURE" }
            Chart {
                Layout.fillWidth: true
                Layout.fillHeight: true
                max: 100
                series: [{ key: "pressure", color: sum.pressureColor, alpha: 0.6 }]
            }
        }
        Pane {
            visible: sum.tab === "memory" && !sum.narrow
            Layout.preferredWidth: 220
            Layout.fillHeight: true
            Item { Layout.fillHeight: true }
            Stat { Layout.fillWidth: true; label: "App Memory"; value: Mon.bytes(sum.m.app, 2) }
            Stat { Layout.fillWidth: true; label: "Wired Memory"; value: Mon.bytes(sum.m.wired, 2) }
            Stat { Layout.fillWidth: true; label: "Compressed"; value: sum.m.zram ? Mon.bytes(sum.m.compressed, 2) : "Zero KB" }
            StackBar {
                Layout.fillWidth: true
                Layout.topMargin: 4
                implicitHeight: 6
                total: Math.max(1, sum.m.total)
                parts: [{ v: sum.m.app, c: Look.memColor }, { v: sum.m.wired, c: Look.sysColor }, { v: sum.m.compressed, c: Look.swapColor }, { v: sum.m.cached, c: Look.faint }]
            }
            Item { Layout.fillHeight: true }
        }

        Pane {
            visible: sum.tab === "energy"
            Layout.fillWidth: true
            Layout.fillHeight: true
            Caption { Layout.fillWidth: true; text: "ENERGY IMPACT" }
            Chart {
                Layout.fillWidth: true
                Layout.fillHeight: true
                max: 0
                floor: 10
                series: [{ key: "energy", color: Look.energyColor }]
            }
        }
        Pane {
            visible: sum.tab === "energy" && !sum.narrow && !!Mon.battery
            Layout.fillWidth: true
            Layout.fillHeight: true
            Caption { Layout.fillWidth: true; text: "BATTERY" }
            Chart {
                Layout.fillWidth: true
                Layout.fillHeight: true
                max: 100
                series: [{ key: "battery", color: Look.batteryColor }]
            }
        }
        Pane {
            visible: sum.tab === "energy"
            Layout.preferredWidth: sum.narrow ? Math.max(168, Math.round(sum.width * 0.48)) : 230
            Layout.fillHeight: true
            Item { Layout.fillHeight: true }
            Stat { Layout.fillWidth: true; label: sum.narrow ? "Impact" : "Energy Impact"; value: Mon.energyTotal.toFixed(1) }
            Stat { visible: !!Mon.battery; Layout.fillWidth: true; label: sum.narrow ? "Charge" : "Remaining charge"; value: Mon.battery ? Mon.battery.level + "%" : "" }
            Stat {
                visible: !!Mon.battery
                Layout.fillWidth: true
                label: sum.narrow ? (Mon.battery && Mon.battery.status === "Charging" ? "Until full" : "Remaining") : (Mon.battery && Mon.battery.status === "Charging" ? "Time until full" : "Time remaining")
                value: Mon.battery && Mon.battery.remaining ? Mon.remaining(Mon.battery.remaining) : Mon.battery && Mon.battery.plugged ? "Plugged in" : "Calculating"
            }
            Stat { visible: !!Mon.battery && !!Mon.battery.power; Layout.fillWidth: true; label: sum.narrow ? "Power" : "Power draw"; value: Mon.battery && Mon.battery.power ? Mon.battery.power.toFixed(1) + " W" : "" }
            Stat { visible: !Mon.battery; Layout.fillWidth: true; label: sum.narrow ? "Source" : "Power source"; value: "AC power" }
            Item { Layout.fillHeight: true }
        }

        Pane {
            visible: sum.tab === "disk"
            Layout.preferredWidth: sum.narrow ? Math.max(162, Math.round(sum.width * 0.46)) : 210
            Layout.fillHeight: true
            Item { Layout.fillHeight: true }
            Stat { Layout.fillWidth: true; label: sum.narrow ? "Read" : "Data read"; value: Mon.bytes(sum.total(Mon.disks, "rt"), 2) }
            Stat { Layout.fillWidth: true; label: sum.narrow ? "Written" : "Data written"; value: Mon.bytes(sum.total(Mon.disks, "wt"), 2) }
            Stat { Layout.fillWidth: true; label: sum.narrow ? "Read/s" : "Data read/sec"; value: Mon.bytes(sum.total(Mon.disks, "r"), 1); swatch: Look.diskColor }
            Stat { Layout.fillWidth: true; label: sum.narrow ? "Write/s" : "Data written/sec"; value: Mon.bytes(sum.total(Mon.disks, "w"), 1); swatch: Look.diskWriteColor }
            Item { Layout.fillHeight: true }
        }
        Pane {
            visible: sum.tab === "disk"
            Layout.fillWidth: true
            Layout.fillHeight: true
            Caption { Layout.fillWidth: true; text: "DATA" }
            Chart {
                Layout.fillWidth: true
                Layout.fillHeight: true
                max: 0
                floor: 1048576
                series: [{ key: "disk.r", color: Look.diskColor }, { key: "disk.w", color: Look.diskWriteColor }]
            }
        }
        Pane {
            visible: sum.tab === "disk" && !sum.narrow
            Layout.preferredWidth: 260
            Layout.fillHeight: true
            Caption { Layout.fillWidth: true; text: "VOLUMES" }
            Flickable {
                Layout.fillWidth: true
                Layout.fillHeight: true
                contentHeight: vcol.implicitHeight
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                ColumnLayout {
                    id: vcol
                    width: parent.width
                    spacing: 8
                    Repeater {
                        model: Mon.volumes.length
                        delegate: ColumnLayout {
                            required property int index
                            readonly property var modelData: Mon.volumes[index] || ({ point: "", free: 0, total: 0, used: 0 })
                            Layout.fillWidth: true
                            spacing: 3
                            RowLayout {
                                Layout.fillWidth: true
                                Text { Layout.fillWidth: true; text: modelData.point; color: Look.text; elide: Text.ElideMiddle; font.family: Look.sans; font.pixelSize: 11 }
                                Text { text: Mon.bytes(modelData.free, 1) + " free of " + Mon.bytes(modelData.total, 0); color: Look.sub; font.family: Look.sans; font.pixelSize: 10 }
                            }
                            StackBar {
                                Layout.fillWidth: true
                                implicitHeight: 5
                                total: modelData.total
                                parts: [{ v: modelData.used, c: modelData.used / modelData.total > 0.9 ? Look.bad : Look.diskColor }]
                            }
                        }
                    }
                }
            }
        }

        Pane {
            visible: sum.tab === "network" && !sum.narrow
            Layout.preferredWidth: 210
            Layout.fillHeight: true
            Item { Layout.fillHeight: true }
            Stat { Layout.fillWidth: true; label: "Packets in"; value: sum.total(sum.phys, "rxpt").toLocaleString(Qt.locale(), "f", 0) }
            Stat { Layout.fillWidth: true; label: "Packets out"; value: sum.total(sum.phys, "txpt").toLocaleString(Qt.locale(), "f", 0) }
            Stat { Layout.fillWidth: true; label: "Packets in/sec"; value: String(sum.total(sum.phys, "rxp")); swatch: Look.netColor }
            Stat { Layout.fillWidth: true; label: "Packets out/sec"; value: String(sum.total(sum.phys, "txp")); swatch: Look.netSendColor }
            Item { Layout.fillHeight: true }
        }
        Pane {
            visible: sum.tab === "network"
            Layout.fillWidth: true
            Layout.fillHeight: true
            Caption { Layout.fillWidth: true; text: "DATA" }
            Chart {
                Layout.fillWidth: true
                Layout.fillHeight: true
                max: 0
                floor: 12500
                series: [{ key: "net.rx", color: Look.netColor }, { key: "net.tx", color: Look.netSendColor }]
            }
        }
        Pane {
            visible: sum.tab === "network"
            Layout.preferredWidth: sum.narrow ? Math.max(162, Math.round(sum.width * 0.48)) : 210
            Layout.fillHeight: true
            Item { Layout.fillHeight: true }
            Stat { Layout.fillWidth: true; label: sum.narrow ? "Received" : "Data received"; value: Mon.bytes(sum.total(sum.phys, "rxt"), 2) }
            Stat { Layout.fillWidth: true; label: sum.narrow ? "Sent" : "Data sent"; value: Mon.bytes(sum.total(sum.phys, "txt"), 2) }
            Stat { Layout.fillWidth: true; label: sum.narrow ? "Recv/s" : "Data received/sec"; value: Mon.bytes(sum.total(sum.phys, "rx"), 1); swatch: sum.narrow ? Look.netColor : "transparent" }
            Stat { Layout.fillWidth: true; label: sum.narrow ? "Sent/s" : "Data sent/sec"; value: Mon.bytes(sum.total(sum.phys, "tx"), 1); swatch: sum.narrow ? Look.netSendColor : "transparent" }
            Item { Layout.fillHeight: true }
        }

        Repeater {
            model: sum.tab === "gpu" ? Mon.gpus.length : 0
            delegate: Pane {
                id: gp
                required property int index
                readonly property var modelData: Mon.gpus[index] || ({ card: "", name: "", busy: null })
                readonly property bool hasBusy: modelData.busy !== null && modelData.busy !== undefined
                Layout.fillWidth: true
                Layout.fillHeight: true
                Caption { Layout.fillWidth: true; text: (gp.modelData.name || "GPU").toUpperCase(); elide: Text.ElideRight }
                Chart {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    max: 100
                    series: gp.hasBusy ? [{ key: "gpu." + gp.modelData.card, color: Look.gpuColor }] : []
                    Text {
                        visible: !gp.hasBusy
                        anchors.centerIn: parent
                        width: parent.width - 20
                        horizontalAlignment: Text.AlignHCenter
                        wrapMode: Text.WordWrap
                        text: "Usage not available"
                        color: Look.sub
                        font.family: Look.sans
                        font.pixelSize: 12
                    }
                }
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 14
                    Stat { label: "Usage"; value: gp.hasBusy ? Mon.pct(gp.modelData.busy, 0) : "—" }
                    Stat { visible: !!gp.modelData.vram_total; label: "Memory"; value: Mon.bytes(gp.modelData.vram_used || 0, 1) + " of " + Mon.bytes(gp.modelData.vram_total || 0, 0) }
                    Stat { visible: !!gp.modelData.freq; label: "Clock"; value: Mon.mhz(gp.modelData.freq) }
                    Stat { visible: gp.modelData.temp !== null && gp.modelData.temp !== undefined; label: "Temp"; value: Math.round(gp.modelData.temp || 0) + " °C" }
                }
            }
        }
        Text {
            visible: sum.tab === "gpu" && Mon.gpus.length === 0
            Layout.fillWidth: true
            Layout.fillHeight: true
            horizontalAlignment: Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
            text: "No graphics card was found."
            color: Look.sub
            font.family: Look.sans
            font.pixelSize: 13
        }
    }
}
