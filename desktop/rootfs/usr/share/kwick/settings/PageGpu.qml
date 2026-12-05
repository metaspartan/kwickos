import QtQuick
import QtQuick.Layouts

ColumnLayout {
    id: page
    spacing: 10

    property string kernel: ""
    property bool driversLoaded: false
    property bool driversInstalled: false
    property var missingPkgs: []

    function loadGpu() {
        Sys.run("kwick-gpu status --json 2>/dev/null", function (out) {
            try {
                var d = JSON.parse(out)
                page.driversInstalled = d.installed === true
                page.missingPkgs = Array.isArray(d.missing) ? d.missing : []
                page.driversLoaded = true
            } catch (e) {
                page.driversLoaded = true
                page.driversInstalled = Sys.compositor === "gpu"
                page.missingPkgs = []
            }
        })
    }

    Component.onCompleted: {
        Sys.run("uname -r", function (out) { page.kernel = out.trim() })
        loadGpu()
    }

    SectionTitle { text: "GRAPHICS" }
    Card {
        Cell {
            title: "Compositor"
            subtitle: Sys.compositor === "gpu" ? "Hardware OpenGL: window effects can animate"
                    : Sys.compositor === "software" ? "Software OpenGL (llvmpipe): KWin turns animations off"
                    : Sys.compositor === "" ? "Checking the compositor…"
                    : "No OpenGL compositor running"
            Rectangle {
                visible: Sys.compositor !== ""
                implicitWidth: cl.implicitWidth + 20
                implicitHeight: 24
                radius: 12
                color: Sys.compositor === "gpu" ? Theme.goodBg : Sys.compositor === "software" ? Theme.warnBg : Theme.badBg
                Text {
                    id: cl
                    anchors.centerIn: parent
                    text: Sys.compositor === "gpu" ? "GPU" : Sys.compositor === "software" ? "Software" : "None"
                    color: Sys.compositor === "gpu" ? Theme.good : Sys.compositor === "software" ? Theme.warn : Theme.bad
                    font.family: Theme.sans
                    font.pixelSize: 12
                    font.weight: Font.DemiBold
                }
            }
        }
        Cell {
            title: "Rendering backend"
            subtitle: "Reported by KWin"
            last: true
            Text { text: Sys.compositorType !== "" ? Sys.compositorType : "unknown"; color: Theme.sub; font.family: Theme.mono; font.pixelSize: 13 }
        }
    }

    SectionTitle { text: "DETECTED HARDWARE" }
    Rectangle {
        Layout.fillWidth: true
        implicitHeight: gtxt.implicitHeight + 28
        radius: 12
        color: Theme.card
        border.width: 1
        border.color: Theme.line
        Text {
            id: gtxt
            anchors.fill: parent
            anchors.margins: 14
            text: Sys.gpuInfo !== "" ? Sys.gpuInfo : "Detecting…"
            color: Theme.text
            font.family: Theme.mono
            font.pixelSize: 12
            wrapMode: Text.WrapAnywhere
            lineHeight: 1.25
        }
    }

    SectionTitle { text: "DRIVERS" }
    Card {
        Cell {
            last: true
            title: page.driversInstalled ? "Graphics drivers" : "Install graphics drivers"
            subtitle: !page.driversLoaded ? "Checking installed Mesa, Vulkan and vendor firmware…"
                    : page.driversInstalled ? "Mesa, Vulkan and vendor firmware for the detected GPU are installed."
                    : page.missingPkgs.length > 0 ? "Missing: " + page.missingPkgs.slice(0, 6).join(", ") + (page.missingPkgs.length > 6 ? "…" : "") + ". Log in again after installing."
                    : "Mesa, Vulkan and vendor firmware for the detected GPU. Log in again afterwards."
            Rectangle {
                visible: page.driversLoaded && page.driversInstalled
                implicitWidth: dl.implicitWidth + 20
                implicitHeight: 24
                radius: 12
                color: Theme.goodBg
                Text {
                    id: dl
                    anchors.centerIn: parent
                    text: "Installed"
                    color: Theme.good
                    font.family: Theme.sans
                    font.pixelSize: 12
                    font.weight: Font.DemiBold
                }
            }
            Btn {
                visible: page.driversLoaded && !page.driversInstalled
                text: "Install drivers"
                primary: true
                onClicked: Sys.terminal(Sys.elevated("/usr/sbin/kwick-gpu install"), page.loadGpu)
            }
        }
    }

    SectionTitle { text: "KERNEL" }
    Card {
        Cell {
            last: true
            title: "Linux " + page.kernel
            subtitle: "Install, try and roll back kernels in Updates"
            Btn {
                text: "Updates…"
                onClicked: {
                    for (var i = 0; i < win.pages.length; i++)
                        if (win.pages[i].page === "PageUpdate.qml") win.current = i
                }
            }
        }
    }
}
