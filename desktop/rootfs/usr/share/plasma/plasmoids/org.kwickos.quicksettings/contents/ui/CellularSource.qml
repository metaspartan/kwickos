import QtQuick
import org.kde.plasma.plasma5support as P5Support

Item {
    id: source

    property bool available: false
    property bool enabled: false
    property string carrier: ""
    property string tech: ""
    property int bars: 0
    property int signalPercent: 0
    property string state: ""
    property bool locked: false
    property bool roaming: false
    property string mode: "auto"
    property string number: ""
    property string simState: ""
    property bool watching: false
    property string statusSource: ""

    readonly property string subtitle: !available ? ""
        : locked ? "SIM Locked"
        : !enabled ? "Off"
        : carrier !== "" ? (tech !== "" ? carrier + " · " + tech : carrier)
        : state === "searching" ? "Searching…"
        : "On"

    function refresh() {
        if (statusSource)
            status.disconnectSource(statusSource)
        statusSource = "kwick-cellular status 2>/dev/null #" + Date.now()
        status.connectSource(statusSource)
    }

    function setEnabled(on) {
        enabled = on
        run.connectSource("kwick-cellular data " + (on ? "on" : "off") + " 2>/dev/null #" + Date.now())
    }

    function toggle() {
        setEnabled(!enabled)
    }

    function setRoaming(on) {
        roaming = on
        run.connectSource("kwick-cellular roaming " + (on ? "on" : "off") + " 2>/dev/null #" + Date.now())
    }

    function setMode(nextMode) {
        if (nextMode !== "auto" && nextMode !== "5g" && nextMode !== "4g" && nextMode !== "3g")
            return
        mode = nextMode
        run.connectSource("kwick-cellular mode " + nextMode + " 2>/dev/null #" + Date.now())
    }

    P5Support.DataSource {
        id: status
        engine: "executable"
        interval: source.watching && source.available ? 15000 : 0
        onNewData: (src, data) => {
            if (src !== source.statusSource)
                return
            const out = String(data["stdout"] || "").trim()
            if (data["exit code"] !== 0 || out === "") {
                source.available = false
                status.disconnectSource(src)
                source.statusSource = ""
                return
            }
            try {
                const s = JSON.parse(out)
                const modems = s.modems || []
                const m = modems.length > 0 ? modems[0] : null
                source.available = s.available === true && m !== null
                source.enabled = s.enabled === true
                source.carrier = m ? (m.carrier || "") : ""
                source.tech = m ? (m.tech || "") : ""
                source.bars = m ? (Number(m.bars) || 0) : 0
                source.signalPercent = m ? (Number(m.signal) || 0) : 0
                source.state = m ? (m.state || "") : ""
                source.locked = !!(m && m.sim && m.sim.locked)
                source.roaming = !!(m && m.roaming_allowed)
                source.mode = m && m.preferred_mode ? String(m.preferred_mode) : "auto"
                source.number = m && m.phone_number ? String(m.phone_number) : ""
                source.simState = !m || !m.sim || !m.sim.present ? "absent"
                    : m.sim.locked ? (m.sim.lock_reason || "locked")
                    : "ready"
            } catch (e) {
                source.available = false
            }
            if (!source.watching || !source.available) {
                status.disconnectSource(src)
                source.statusSource = ""
            }
        }
    }

    P5Support.DataSource {
        id: run
        engine: "executable"
        onNewData: src => {
            disconnectSource(src)
            source.refresh()
        }
    }

    onWatchingChanged: {
        if (!watching && statusSource) {
            status.disconnectSource(statusSource)
            statusSource = ""
        } else if (watching && available) {
            refresh()
        }
    }

    Component.onCompleted: refresh()
}
