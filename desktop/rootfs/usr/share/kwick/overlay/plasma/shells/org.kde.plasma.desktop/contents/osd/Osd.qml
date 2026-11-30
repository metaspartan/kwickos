import QtQuick
import QtQuick.Window
import org.kde.plasma.core as PlasmaCore
import org.kde.plasma.plasma5support as P5Support

PlasmaCore.Dialog {
    id: dialog

    location: PlasmaCore.Types.Floating
    type: mac ? PlasmaCore.Dialog.Notification : PlasmaCore.Dialog.OnScreenDisplay
    outputOnly: true

    property bool mac: true
    property int timeout: 1800
    property var osdValue
    property int osdMaxValue: 100
    property string osdAdditionalText: ""
    property string icon
    property bool showingProgress: false

    readonly property string lnfCommand: "kreadconfig6 --file kdeglobals --group KDE --key LookAndFeelPackage"

    property Item stockItem: OsdItem {
        timeout: dialog.timeout
        osdValue: dialog.osdValue
        osdMaxValue: dialog.osdMaxValue
        osdAdditionalText: dialog.osdAdditionalText
        icon: dialog.icon
        showingProgress: dialog.showingProgress
    }

    property Item macItem: MacOsdItem {
        osdValue: dialog.osdValue
        osdMaxValue: dialog.osdMaxValue
        osdAdditionalText: dialog.osdAdditionalText
        icon: dialog.icon
        showingProgress: dialog.showingProgress
    }

    mainItem: mac ? macItem : stockItem

    function place() {
        if (!mac || !mainItem)
            return
        const s = mainItem.Screen
        x = s.virtualX + s.width - width - 10
        y = s.virtualY + 36 + 8
    }

    onWidthChanged: place()
    onHeightChanged: place()
    onMacChanged: place()
    onVisibleChanged: {
        if (visible) {
            place()
            dialog.lnf.connectSource(dialog.lnfCommand)
        }
    }

    property P5Support.DataSource lnf: P5Support.DataSource {
        engine: "executable"
        onNewData: (source, data) => {
            const pkg = String(data["stdout"] || "").trim()
            if (pkg.length > 0)
                dialog.mac = pkg === "org.kwickos.macos"
            disconnectSource(source)
        }
    }

    Component.onCompleted: dialog.lnf.connectSource(dialog.lnfCommand)
}
