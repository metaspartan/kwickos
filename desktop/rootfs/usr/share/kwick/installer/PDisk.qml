import QtQuick
import QtQuick.Layouts

PageFrame {
    id: p
    icon: "icons/drive-internal.svg"
    title: "Select a Disk"
    subtitle: "Choose the disk where you want to install KwickOS."
    maxWidth: 640
    canContinue: Inst.diskValid()
    firstFocus: tiles

    readonly property var sel: Inst.diskByPath(Inst.disk)
    readonly property var usableDisks: Inst.disks.filter(function (d) { return Inst.usable(d) })

    Component.onCompleted: {
        if (!Inst.disksLoaded) Inst.loadDisks()
        if (Inst.mode === "manual") Inst.loadPartitions()
    }

    Connections {
        target: Inst
        function onDiskChanged() { if (Inst.mode === "manual") Inst.loadPartitions() }
        function onModeChanged() {
            if (Inst.mode === "manual") { Inst.loadPartitions(); Inst.encrypt = false }
            else if (Inst.mode === "alongside") { Inst.encrypt = false }
        }
    }

    function partOptions(allowNone) {
        var o = allowNone ? [{ id: "", label: "None" }] : []
        Inst.partitions.forEach(function (x) {
            var bits = [Inst.bytes(x.size)]
            if (x.fstype) bits.push(x.fstype)
            if (x.label) bits.push("“" + x.label + "”")
            o.push({ id: x.path, label: x.path.replace("/dev/", "") + "  ·  " + bits.join(", "), sub: "" })
        })
        return o
    }

    readonly property string osName: Inst.alongsideOs(sel)
    readonly property bool showAlongside: !!sel && (sel.along.possible || Inst.hasData(sel))
    readonly property var otherPart: {
        if (!sel) return null
        var want = sel.systems.length ? String(sel.systems[0].partition) : ""
        for (var i = 0; i < sel.parts.length; i++)
            if (sel.parts[i].path === want) return sel.parts[i]
        return null
    }
    readonly property real otherBytes: otherPart ? Number(otherPart.size_bytes || 0) : 0
    readonly property real otherUsed: otherPart ? Math.max(0, Number(otherPart.used_bytes || 0)) : 0

    function typeIds() {
        var l = []
        if (showAlongside && sel.along.possible) l.push("alongside")
        l.push("erase", "manual")
        return l
    }

    function moveType(d) {
        var l = typeIds()
        var i = l.indexOf(Inst.mode)
        var j = Math.max(0, Math.min(l.length - 1, i + d))
        if (j !== i) Inst.pickMode(l[j])
    }

    function partName(x) {
        var n = String(x.os || "")
        if (n === "") n = String(x.label || "")
        if (n === "") n = String(x.name || "")
        if (n === "") n = String(x.path || "").replace("/dev/", "")
        var fs = String(x.fs || "")
        if (fs === "BitLocker") return n + " (BitLocker encrypted)"
        return fs !== "" ? n + " · " + fs.toUpperCase() : n
    }

    function partSize(x) {
        var s = Inst.bytes(Number(x.size_bytes || 0))
        var u = Number(x.used_bytes || -1)
        return u > 0 ? Inst.bytes(u) + " used of " + s : s
    }

    function moveSel(d) {
        var list = Inst.disks
        var i = -1
        for (var k = 0; k < list.length; k++) if (list[k].path === Inst.disk) i = k
        for (var j = i + d; j >= 0 && j < list.length; j += d) {
            if (Inst.usable(list[j])) { Inst.disk = list[j].path; return }
        }
    }

    Item {
        Layout.fillWidth: true
        implicitHeight: 160
        visible: !Inst.disksLoaded
        Column {
            anchors.centerIn: parent
            spacing: 12
            Spinner { anchors.horizontalCenter: parent.horizontalCenter; size: 22 }
            Text { text: "Looking for disks…"; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 13 }
        }
    }

    ColumnLayout {
        Layout.fillWidth: true
        visible: Inst.disksLoaded && p.usableDisks.length === 0
        spacing: 12
        Text {
            Layout.fillWidth: true
            Layout.topMargin: 20
            text: Inst.disksError !== "" ? Inst.disksError
                  : Inst.disks.length === 0 && Inst.liveHidden ? "The only disk found is the KwickOS installer itself. If this computer has an internal disk, it may need a driver the installer doesn’t have yet."
                  : "No disk large enough for KwickOS was found. Connect a disk of at least " + Inst.bytes(Inst.minDiskBytes) + ", then check again."
            color: Inst.disksError !== "" ? Theme.bad : Theme.sub
            font.family: Theme.sans
            font.pixelSize: 14
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.WordWrap
        }
        KButton {
            Layout.alignment: Qt.AlignHCenter
            text: "Check Again"
            onClicked: Inst.loadDisks()
        }
    }

    FocusScope {
        id: tiles
        Layout.fillWidth: true
        implicitHeight: flow.implicitHeight
        visible: Inst.disksLoaded && Inst.disks.length > 0
        activeFocusOnTab: true
        Keys.onLeftPressed: p.moveSel(-1)
        Keys.onRightPressed: p.moveSel(1)

        Flow {
            id: flow
            width: Math.min(parent.width, Math.max(0, Inst.disks.length * 172 - 12))
            anchors.horizontalCenter: parent.horizontalCenter
            spacing: 12

            Repeater {
                model: Inst.disks
                delegate: Item {
                    id: tile
                    required property var modelData
                    readonly property bool ok: Inst.usable(modelData)
                    readonly property bool on: Inst.disk === modelData.path
                    width: 160
                    height: 190

                    Rectangle {
                        anchors.fill: parent
                        radius: 14
                        color: tile.on ? Theme.accentSoft : tma.containsMouse && tile.ok ? Theme.hover : "transparent"
                        border.width: tile.on ? 2 : 0
                        border.color: Theme.accent
                        Behavior on color { ColorAnimation { duration: 140 } }
                    }
                    Rectangle {
                        anchors.fill: parent
                        anchors.margins: -3
                        radius: 17
                        color: "transparent"
                        border.width: 3.5
                        border.color: Theme.focusRing
                        visible: tile.on && tiles.activeFocus
                    }

                    Column {
                        anchors.horizontalCenter: parent.horizontalCenter
                        y: 12
                        width: parent.width - 20
                        spacing: 4
                        opacity: tile.ok ? 1 : 0.42

                        Image {
                            anchors.horizontalCenter: parent.horizontalCenter
                            width: 76
                            height: 76
                            source: tile.modelData.removable || tile.modelData.transport === "usb" ? "icons/drive-external.svg" : "icons/drive-internal.svg"
                            sourceSize.width: 152
                            sourceSize.height: 152
                            smooth: true
                        }
                        Text {
                            width: parent.width
                            topPadding: 4
                            text: Inst.diskTitle(tile.modelData)
                            color: Theme.text
                            font.family: Theme.sans
                            font.pixelSize: 13
                            font.weight: Font.Medium
                            horizontalAlignment: Text.AlignHCenter
                            elide: Text.ElideRight
                            maximumLineCount: 2
                            wrapMode: Text.Wrap
                        }
                        Text {
                            width: parent.width
                            text: Inst.bytes(tile.modelData.size) + (tile.modelData.size > 0 ? " · " : "") + Inst.transportName(tile.modelData)
                            color: Theme.sub
                            font.family: Theme.sans
                            font.pixelSize: 12
                            horizontalAlignment: Text.AlignHCenter
                            elide: Text.ElideRight
                        }
                        Text {
                            width: parent.width
                            visible: text !== ""
                            text: Inst.systemsText(tile.modelData)
                            color: Theme.text
                            opacity: 0.8
                            font.family: Theme.sans
                            font.pixelSize: 11
                            font.weight: Font.Medium
                            horizontalAlignment: Text.AlignHCenter
                            elide: Text.ElideRight
                        }
                        Text {
                            width: parent.width
                            visible: !tile.ok
                            text: tile.modelData.live ? "KwickOS installer" : "Too small"
                            color: Theme.sub
                            font.family: Theme.sans
                            font.pixelSize: 11
                            font.italic: true
                            horizontalAlignment: Text.AlignHCenter
                        }
                    }

                    MouseArea {
                        id: tma
                        anchors.fill: parent
                        hoverEnabled: true
                        enabled: tile.ok
                        cursorShape: tile.ok ? Qt.PointingHandCursor : Qt.ArrowCursor
                        onClicked: { Inst.disk = tile.modelData.path; tiles.forceActiveFocus() }
                    }
                }
            }
        }
    }

    ColumnLayout {
        Layout.fillWidth: true
        Layout.topMargin: 10
        spacing: 14
        visible: Inst.disksLoaded && p.usableDisks.length > 0
        opacity: p.sel ? 1 : 0.5
        enabled: !!p.sel

        Text {
            Layout.leftMargin: 4
            text: "INSTALLATION TYPE"
            color: Theme.sub
            font.family: Theme.sans
            font.pixelSize: 11
            font.weight: Font.DemiBold
            font.letterSpacing: 0.4
        }

        KCard {
            id: types
            activeFocusOnTab: true
            Keys.onUpPressed: p.moveType(-1)
            Keys.onDownPressed: p.moveType(1)

            TypeRow {
                visible: p.showAlongside
                title: "Install alongside " + (p.osName !== "" ? p.osName : "the other system")
                subtitle: p.sel && p.sel.along.possible
                          ? (p.sel.along.method === "shrink"
                             ? "Keep " + p.osName + " and its files. Its drive shrinks to make room, and you choose a system each time the computer starts."
                             : "Keep " + p.osName + " and use the free space on this disk. You choose a system each time the computer starts.")
                          : ""
                note: p.sel && !p.sel.along.possible ? p.sel.along.reason : ""
                noteColor: Theme.warn
                available: !!p.sel && p.sel.along.possible
                selected: Inst.mode === "alongside"
                focused: types.activeFocus && Inst.mode === "alongside"
                onPicked: { Inst.pickMode("alongside"); types.forceActiveFocus() }
            }
            TypeRow {
                title: "Erase disk and install KwickOS"
                subtitle: !p.sel ? "" : Inst.hasData(p.sel) ? "Deletes " + Inst.lossText(p.sel) + "." : "KwickOS uses the whole disk."
                selected: Inst.mode === "erase"
                focused: types.activeFocus && Inst.mode === "erase"
                onPicked: { Inst.pickMode("erase"); types.forceActiveFocus() }
            }
            TypeRow {
                title: "Use existing partitions"
                subtitle: "Choose the partitions for KwickOS yourself. The ones you pick are formatted."
                selected: Inst.mode === "manual"
                focused: types.activeFocus && Inst.mode === "manual"
                last: true
                onPicked: { Inst.pickMode("manual"); types.forceActiveFocus() }
            }
        }

        KCard {
            visible: Inst.mode === "alongside" && !!p.sel && p.sel.along.possible
            padding: 18
            spacing: 14

            SplitBar {
                id: split
                otherName: p.osName
                shrink: p.sel ? p.sel.along.method === "shrink" : true
                other: !p.sel ? 0 : p.sel.along.method === "shrink" ? p.sel.along.partBytes : p.otherBytes
                otherUsed: p.sel ? (p.sel.along.method === "shrink" ? p.sel.along.used : p.otherUsed) : 0
                value: Inst.kwickBytes
                minValue: p.sel ? p.sel.along.min : 0
                maxValue: p.sel ? p.sel.along.max : 0
                onMoved: (v) => Inst.kwickBytes = v
            }

            Text {
                Layout.fillWidth: true
                text: !p.sel ? "" : p.sel.along.method === "shrink"
                      ? "Drag to share the space. " + p.osName + " keeps all of its files, and the darker part of its bar is what it already uses."
                      : "KwickOS goes into the free space on this disk. " + p.osName + " isn’t changed."
                color: Theme.sub
                font.family: Theme.sans
                font.pixelSize: 12
                lineHeight: 1.15
                wrapMode: Text.WordWrap
            }

            Text {
                Layout.fillWidth: true
                visible: !!p.sel && p.sel.along.method === "shrink"
                text: "Back up important files first. Resizing a drive is safe when " + p.osName + " was shut down properly, but a power cut during the resize can damage it. " + p.osName + " checks its drive once the next time it starts."
                color: Theme.sub
                font.family: Theme.sans
                font.pixelSize: 12
                lineHeight: 1.15
                wrapMode: Text.WordWrap
            }

            Text {
                Layout.fillWidth: true
                visible: !!p.sel && p.sel.along.warning !== ""
                text: p.sel ? p.sel.along.warning : ""
                color: Theme.warn
                font.family: Theme.sans
                font.pixelSize: 12
                lineHeight: 1.15
                wrapMode: Text.WordWrap
            }
        }

        Rectangle {
            Layout.fillWidth: true
            visible: Inst.mode === "erase" && Inst.hasData(p.sel)
            implicitHeight: lossCol.implicitHeight + 28
            radius: Theme.radius
            color: Qt.rgba(Theme.bad.r, Theme.bad.g, Theme.bad.b, Theme.dark ? 0.12 : 0.07)
            border.width: 1
            border.color: Qt.rgba(Theme.bad.r, Theme.bad.g, Theme.bad.b, 0.32)

            ColumnLayout {
                id: lossCol
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: 14
                anchors.leftMargin: 16
                anchors.rightMargin: 16
                spacing: 6
                Text {
                    Layout.fillWidth: true
                    text: "Erasing deletes everything on " + Inst.diskTitle(p.sel) + ":"
                    color: Theme.text
                    font.family: Theme.sans
                    font.pixelSize: 13
                    font.weight: Font.DemiBold
                    wrapMode: Text.WordWrap
                }
                Repeater {
                    model: Inst.dataParts(p.sel)
                    delegate: RowLayout {
                        id: lr
                        required property var modelData
                        Layout.fillWidth: true
                        spacing: 8
                        Rectangle { implicitWidth: 6; implicitHeight: 6; radius: 3; color: Theme.bad; Layout.alignment: Qt.AlignVCenter }
                        Text {
                            Layout.fillWidth: true
                            text: p.partName(lr.modelData)
                            color: Theme.text
                            font.family: Theme.sans
                            font.pixelSize: 12
                            elide: Text.ElideRight
                        }
                        Text {
                            text: p.partSize(lr.modelData)
                            color: Theme.sub
                            font.family: Theme.sans
                            font.pixelSize: 12
                        }
                    }
                }
            }
        }

        Text {
            Layout.fillWidth: true
            Layout.leftMargin: 20
            Layout.rightMargin: 20
            visible: !p.sel
            text: "Select a disk to continue."
            color: Theme.sub
            font.family: Theme.sans
            font.pixelSize: 13
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.WordWrap
        }

        KCard {
            visible: Inst.mode === "manual" && !!p.sel
            KRow {
                title: "System"
                subtitle: "Required. KwickOS is installed here."
                KPopup {
                    implicitWidth: 250
                    options: p.partOptions(false)
                    current: Inst.rootPart
                    placeholder: Inst.partitions.length ? "Choose…" : "No partitions"
                    onPicked: (id) => Inst.rootPart = id
                }
            }
            KRow {
                title: "EFI system partition"
                subtitle: Inst.firmware === "uefi" ? "Required on this computer" : "Optional on BIOS computers"
                KPopup {
                    implicitWidth: 250
                    options: p.partOptions(Inst.firmware !== "uefi")
                    current: Inst.efiPart
                    placeholder: Inst.partitions.length ? "Choose…" : "No partitions"
                    onPicked: (id) => Inst.efiPart = id
                }
            }
            KRow {
                title: "Home"
                subtitle: "Optional. Keeps your files on their own partition."
                last: true
                KPopup {
                    implicitWidth: 250
                    options: p.partOptions(true)
                    current: Inst.homePart
                    onPicked: (id) => Inst.homePart = id
                }
            }
        }

        Text {
            Layout.fillWidth: true
            visible: Inst.mode === "manual" && !!p.sel && text !== ""
            text: {
                if (Inst.partitions.length === 0) return "This disk has no partitions. Choose Erase Disk, or partition it first with a disk utility."
                if (Inst.rootPart === "") return "Choose a partition for the system."
                if (Inst.rootPart === Inst.efiPart) return "The system and EFI partitions must be different."
                if (Inst.homePart !== "" && (Inst.homePart === Inst.rootPart || Inst.homePart === Inst.efiPart)) return "Home needs its own partition."
                if (Inst.firmware === "uefi" && Inst.efiPart === "") return "This computer starts with UEFI, so an EFI system partition is required."
                return ""
            }
            color: Theme.bad
            font.family: Theme.sans
            font.pixelSize: 12
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.WordWrap
        }

        Disclosure {
            id: adv
            Layout.topMargin: 6
            title: "Advanced Options"
            open: Inst.encrypt || Inst.fs !== "btrfs"

            KCard {
                KRow {
                    title: "File system"
                    subtitle: Inst.fs === "btrfs" ? "Recommended. Takes a snapshot before every update and every hour, so you can undo an update or get back a file." : Inst.fs === "xfs" ? "Fast with very large files. No snapshots: updates can’t be undone and older versions of files aren’t kept." : "Simple and dependable. No snapshots: updates can’t be undone and older versions of files aren’t kept."
                    KSeg {
                        options: [{ id: "btrfs", label: "Btrfs" }, { id: "ext4", label: "ext4" }, { id: "xfs", label: "XFS" }]
                        current: Inst.fs
                        onPicked: (id) => Inst.fs = id
                    }
                }
                KRow {
                    title: "Swap"
                    subtitle: Inst.swap === "zram" ? "Compressed memory, no disk space used" : Inst.swap === "none" ? "Not recommended with little memory" : "A swap file on the system disk"
                    KSeg {
                        options: [{ id: "zram", label: "zram" }, { id: "file:4G", label: "4 GB File" }, { id: "none", label: "None" }]
                        current: Inst.swap
                        onPicked: (id) => Inst.swap = id
                    }
                }
                KRow {
                    title: "Encrypt the disk"
                    subtitle: Inst.mode === "erase" ? "You’ll enter a passphrase every time the computer starts" : "Available when erasing the disk"
                    last: !Inst.encrypt
                    dim: Inst.mode !== "erase"
                    KToggle {
                        enabled: Inst.mode === "erase"
                        checked: Inst.encrypt && Inst.mode === "erase"
                        onToggled: (v) => Inst.encrypt = v
                    }
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    Layout.margins: 16
                    Layout.topMargin: 12
                    visible: Inst.encrypt && Inst.mode === "erase"
                    spacing: 10
                    KField {
                        id: pp1
                        Layout.fillWidth: true
                        password: true
                        placeholder: "Passphrase"
                        text: Inst.passphrase
                        invalid: p.attempted && Inst.passphrase.length < 8
                        onEdited: Inst.passphrase = text
                    }
                    KField {
                        Layout.fillWidth: true
                        password: true
                        placeholder: "Verify passphrase"
                        text: Inst.passphrase2
                        invalid: Inst.passphrase2 !== "" && Inst.passphrase2 !== Inst.passphrase
                        onEdited: Inst.passphrase2 = text
                    }
                    Text {
                        Layout.fillWidth: true
                        text: Inst.passphrase.length > 0 && Inst.passphrase.length < 8 ? "Use at least 8 characters."
                              : Inst.passphrase2 !== "" && Inst.passphrase2 !== Inst.passphrase ? "The passphrases don’t match."
                              : "If you forget this passphrase, your data can’t be recovered."
                        color: (Inst.passphrase.length > 0 && Inst.passphrase.length < 8) || (Inst.passphrase2 !== "" && Inst.passphrase2 !== Inst.passphrase) ? Theme.bad : Theme.sub
                        font.family: Theme.sans
                        font.pixelSize: 12
                        wrapMode: Text.WordWrap
                    }
                }
            }

            Text {
                Layout.leftMargin: 4
                Layout.topMargin: 4
                visible: Inst.bootloaders.length > 0 || Inst.mode === "alongside"
                text: "BOOT LOADER" + (Inst.firmware ? "  ·  " + (Inst.firmwareBits === 32 && Inst.firmware === "uefi" ? "32-BIT " : "") + Inst.firmware.toUpperCase() + " FIRMWARE" : "")
                color: Theme.sub
                font.family: Theme.sans
                font.pixelSize: 11
                font.weight: Font.DemiBold
                font.letterSpacing: 0.4
            }

            KCard {
                visible: Inst.mode === "alongside"
                KRow {
                    title: "GRUB"
                    subtitle: "Needed next to " + p.osName + ". Shows a menu for 5 seconds each time the computer starts, with KwickOS first."
                    last: true
                }
            }

            KCard {
                visible: Inst.bootloaders.length > 0 && Inst.mode !== "alongside"
                Repeater {
                    model: Inst.bootloaders
                    delegate: KRow {
                        id: br
                        required property string modelData
                        required property int index
                        title: Inst.bootName(modelData)
                        subtitle: Inst.bootSub(modelData)
                        last: index === Inst.bootloaders.length - 1
                        Rectangle {
                            visible: br.modelData === Inst.bootDefault
                            implicitWidth: rec.implicitWidth + 14
                            implicitHeight: 20
                            radius: 10
                            color: Theme.accentSoft
                            Text {
                                id: rec
                                anchors.centerIn: parent
                                text: "Recommended"
                                color: Theme.accent
                                font.family: Theme.sans
                                font.pixelSize: 11
                                font.weight: Font.DemiBold
                            }
                        }
                        Rectangle {
                            implicitWidth: 20
                            implicitHeight: 20
                            radius: 10
                            color: Inst.bootloader === br.modelData ? Theme.accent : "transparent"
                            border.width: Inst.bootloader === br.modelData ? 0 : 1.5
                            border.color: Theme.faint
                            Rectangle {
                                anchors.centerIn: parent
                                width: 8
                                height: 8
                                radius: 4
                                color: "#ffffff"
                                visible: Inst.bootloader === br.modelData
                            }
                        }
                        MouseArea {
                            parent: br
                            anchors.fill: parent
                            cursorShape: Qt.PointingHandCursor
                            onClicked: { Inst.bootloader = br.modelData; Inst.bootTouched = true }
                        }
                    }
                }
            }

            Text {
                Layout.fillWidth: true
                Layout.leftMargin: 4
                visible: Inst.bootNote !== ""
                text: Inst.bootNote
                color: Theme.sub
                font.family: Theme.sans
                font.pixelSize: 12
                wrapMode: Text.WordWrap
            }
        }
    }
}
