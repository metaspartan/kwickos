import QtQuick

Item {
    id: scene

    property var entry: null
    property real time: 0
    property real intensity: 0.5
    property real dark: 1
    property point mouse: Qt.point(0.5, 0.5)
    property color accent: "#0a84ff"
    property real renderScale: 0.5
    property bool staticFallback: false
    readonly property bool failed: staticFallback || !entry || fx.status === ShaderEffect.Error

    clip: true

    Item {
        id: canvas

        width: Math.max(1, Math.round(scene.width * scene.renderScale))
        height: Math.max(1, Math.round(scene.height * scene.renderScale))
        transformOrigin: Item.TopLeft
        scale: scene.width / width
        visible: !scene.failed
        layer.enabled: !scene.failed
        layer.smooth: true
        layer.textureSize: Qt.size(width, height)

        ShaderEffect {
            id: fx

            property real time: scene.time
            property real intensity: scene.intensity
            property real dark: scene.dark
            property point resolution: Qt.point(width, height)
            property point mouse: scene.mouse
            property color accent: scene.accent

            anchors.fill: parent
            blending: false
            fragmentShader: !scene.staticFallback && scene.entry ? Qt.resolvedUrl(scene.entry.shader) : ""
        }
    }

    Image {
        anchors.fill: parent
        visible: scene.failed && status === Image.Ready
        asynchronous: true
        fillMode: Image.PreserveAspectCrop
        sourceSize: Qt.size(scene.width, scene.height)
        source: scene.failed && scene.entry ? "file://" + scene.entry.fallback + "contents/" + (scene.dark > 0.5 ? "images_dark" : "images") + "/2560x1440.png" : ""
    }
}
