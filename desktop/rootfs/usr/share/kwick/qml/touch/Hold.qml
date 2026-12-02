import QtQuick

TapHandler {
    id: hold
    property bool fired: false
    signal held(point position)
    enabled: Touch.hold
    acceptedButtons: Qt.LeftButton
    acceptedDevices: PointerDevice.TouchScreen | PointerDevice.Stylus
    longPressThreshold: 0.5
    onPressedChanged: {
        if (pressed)
            fired = false
        else if (fired)
            settle.restart()
    }
    onLongPressed: {
        fired = true
        held(point.position)
    }

    property Timer settle: Timer {
        interval: 250
        onTriggered: hold.fired = false
    }
}
