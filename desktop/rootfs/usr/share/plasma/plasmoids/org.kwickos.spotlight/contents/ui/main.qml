import QtQuick
import QtQuick.Layouts
import QtQuick.Window
import org.kde.plasma.plasmoid
import org.kde.plasma.core as PlasmaCore
import org.kde.plasma.plasma5support as P5Support
import org.kde.ksvg as KSvg
import org.kde.kirigami as Kirigami
import "file:///usr/share/kwick/qml/touch"

PlasmoidItem {
    id: root

    readonly property bool mobileBar: Touch.tablet && Screen.width > 0 && Screen.width < 600

    function search() {
        exec.connectSource("kwick-search")
    }

    preferredRepresentation: fullRepresentation
    Plasmoid.icon: "kwick-spotlight-symbolic"
    Plasmoid.title: "Search"
    Plasmoid.status: mobileBar ? PlasmaCore.Types.HiddenStatus : PlasmaCore.Types.ActiveStatus
    toolTipMainText: "Search"
    toolTipSubText: "Search apps, files and settings"
    Plasmoid.onActivated: search()

    P5Support.DataSource {
        id: exec
        engine: "executable"
        onNewData: source => disconnectSource(source)
    }

    fullRepresentation: MouseArea {
        id: button

        visible: !root.mobileBar
        enabled: !root.mobileBar
        Layout.minimumWidth: root.mobileBar ? 0 : Touch.hit(icon.width + frame.margins.left + frame.margins.right)
        Layout.preferredWidth: Layout.minimumWidth
        Layout.maximumWidth: Layout.minimumWidth
        Layout.fillHeight: true
        onClicked: root.search()

        KSvg.FrameSvgItem {
            id: frame
            anchors.fill: parent
            imagePath: "widgets/menubaritem"
            prefix: button.pressed ? "pressed" : "normal"
        }

        Kirigami.Icon {
            id: icon
            anchors.centerIn: parent
            width: Kirigami.Units.iconSizes.smallMedium
            height: width
            source: "kwick-spotlight-symbolic"
            isMask: true
            color: Kirigami.Theme.textColor
        }
    }
}
