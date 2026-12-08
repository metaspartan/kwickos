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
    readonly property bool shaderFailed: shaderLoader.item ? shaderLoader.item.failed : false
    readonly property bool failed: staticFallback || !entry || shaderFailed

    clip: true

    Rectangle {
        anchors.fill: parent
        gradient: Gradient {
            GradientStop { position: 0.0; color: scene.dark > 0.5 ? "#130b24" : "#e8ebf4" }
            GradientStop { position: 0.55; color: scene.dark > 0.5 ? "#261448" : "#d7dff0" }
            GradientStop { position: 1.0; color: scene.dark > 0.5 ? "#170c2b" : "#cdd5ea" }
        }
    }

    Loader {
        id: shaderLoader

        anchors.fill: parent
        active: !scene.staticFallback && !!scene.entry
        sourceComponent: Item {
            id: canvas

            readonly property bool failed: fx.status === ShaderEffect.Error

            width: Math.max(1, Math.round(scene.width * scene.renderScale))
            height: Math.max(1, Math.round(scene.height * scene.renderScale))
            transformOrigin: Item.TopLeft
            scale: scene.width / width
            visible: !failed
            layer.enabled: !failed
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
                fragmentShader: scene.entry ? Qt.resolvedUrl(scene.entry.shader) : ""
            }
        }
    }

    Image {
        anchors.fill: parent
        visible: scene.failed && status === Image.Ready
        asynchronous: true
        cache: true
        fillMode: Image.PreserveAspectCrop
        sourceSize: scene.width > 0 && scene.height > 0 ? Qt.size(scene.width, scene.height) : Qt.size(1280, 720)
        source: scene.failed && scene.entry ? "file://" + scene.entry.fallback + "contents/" + (scene.dark > 0.5 ? "images_dark" : "images") + "/2560x1440.png" : ""
    }
}
