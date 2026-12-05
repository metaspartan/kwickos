import QtQuick
import QtQuick3D
import QtQuick.Effects
import org.kde.kwin as KWinComponents

Item {
    id: root

    readonly property QtObject targetScreen: KWinComponents.SceneView.screen
    readonly property int faceCount: effect.faceCount
    readonly property real angleTick: 360 / faceCount
    readonly property real faceDistance: 0.5 * width / Math.tan(Math.PI / faceCount)
    readonly property real viewDistance: 0.5 * height / Math.tan(0.5 * camera.fieldOfView * Math.PI / 180)
    readonly property real pull: Math.max(0, effect.pull)
    readonly property real pullBack: Math.max(0.2, Math.min(2, effect.number(effect.configuration.PullBack, 0.72)))
    readonly property real cameraRadius: faceDistance + viewDistance + pull * pullBack * 1.1 * (faceDistance + viewDistance)
    readonly property real cameraHeight: pull * height * 0.95 * Math.min(1.4, pullBack / 0.72)
    readonly property real tilt: Math.atan2(cameraHeight, cameraRadius) * 180 / Math.PI
    readonly property bool lite: effect.configuration.Lite === true
    readonly property real lift: Math.max(0, Math.min(2, effect.number(effect.configuration.WindowLift, 100) / 100))
    readonly property real reflect: lite ? 0 : Math.max(0, Math.min(0.5, effect.number(effect.configuration.Reflection, 0.14)))
    readonly property real faceOpacity: Math.max(0.2, Math.min(1, effect.number(effect.configuration.FaceOpacity, 1)))
    readonly property bool clear: faceOpacity < 0.999
    readonly property bool caps: effect.configuration.Caps !== false
    readonly property real radius: Math.max(0, Math.min(40, effect.number(effect.configuration.CornerRadius, 12)))
    readonly property color capColor: effect.configuration.CapColor === undefined ? "#252836" : effect.configuration.CapColor

    function relative(index) {
        return effect.wrap(effect.azimuth - angleTick * index);
    }

    function facing(index) {
        return Math.max(0, Math.cos(relative(index) * Math.PI / 180));
    }

    function outside(index) {
        return cameraRadius * Math.cos(relative(index) * Math.PI / 180) - faceDistance > 0.5;
    }

    component WindowLayer: Item {
        id: slot
        required property QtObject window
        property bool everything: true
        readonly property bool framed: window.normalWindow || window.dialog
        readonly property real raise: framed ? root.lift * root.pull : 0
        readonly property bool rounded: framed && !root.lite && root.radius > 0
        readonly property bool panel: window.dock && !root.lite

        x: window.x - root.targetScreen.geometry.x
        y: window.y - root.targetScreen.geometry.y
        width: Math.max(1, window.width)
        height: Math.max(1, window.height)
        z: window.stackingOrder
        visible: !window.minimized && (everything || window.desktopWindow)
        scale: 1 + 0.045 * raise

        Loader {
            active: slot.framed && !root.lite
            anchors.fill: parent
            z: -1
            sourceComponent: Rectangle {
                y: 8 + 26 * slot.raise
                radius: root.radius
                color: "black"
                opacity: 0.36 + 0.12 * Math.min(1, slot.raise)
                layer.enabled: true
                layer.effect: MultiEffect {
                    autoPaddingEnabled: true
                    blurEnabled: true
                    blurMax: 64
                    blur: 0.62 + 0.38 * Math.min(1, slot.raise)
                }
            }
        }

        Item {
            id: body
            anchors.fill: parent
            layer.enabled: slot.rounded || slot.panel
            layer.smooth: true
            layer.effect: MultiEffect {
                maskEnabled: true
                maskSource: slot.panel ? panelMask : mask
                maskThresholdMin: slot.panel ? 0.55 : 0.5
                maskSpreadAtMin: slot.panel ? 0.3 : 1.0
            }

            KWinComponents.WindowThumbnail {
                anchors.fill: parent
                wId: slot.window.internalId
            }
        }

        Item {
            id: mask
            anchors.fill: parent
            visible: false
            layer.enabled: slot.rounded
            layer.smooth: true

            Rectangle {
                anchors.fill: parent
                radius: root.radius
                antialiasing: true
            }
        }

        KWinComponents.WindowThumbnail {
            id: panelMask
            anchors.fill: parent
            visible: false
            wId: slot.window.internalId
            layer.enabled: slot.panel
        }
    }

    KWinComponents.WindowModel {
        id: sharedWindowModel
    }

    component FaceContent: Item {
        id: content
        property QtObject desktop: null
        width: root.width
        height: root.height
        clip: true

        Rectangle {
            anchors.fill: parent
            color: "#14151c"
        }

        Repeater {
            model: KWinComponents.WindowFilterModel {
                activity: KWinComponents.Workspace.currentActivity
                desktop: content.desktop
                screenName: root.targetScreen.name
                windowModel: sharedWindowModel
            }
            delegate: WindowLayer {
                required property var model
                window: model.window
                everything: content.desktop !== null
            }
        }
    }

    Texture {
        id: backdropTex
        sourceItem: Item {
            width: Math.max(1, Math.round(root.width / 2))
            height: Math.max(1, Math.round(root.height / 2))

            Rectangle {
                anchors.fill: parent
                gradient: Gradient {
                    GradientStop { position: 0.0; color: "#23263a" }
                    GradientStop { position: 1.0; color: "#0b0c12" }
                }
            }

            Loader {
                anchors.fill: parent
                active: !root.lite
                sourceComponent: Item {
                    id: backdropWallpaper
                    layer.enabled: true
                    layer.effect: MultiEffect {
                        blurEnabled: true
                        blurMax: 48
                        blur: 1.0
                        brightness: -0.22
                        saturation: -0.1
                    }

                    Repeater {
                        model: KWinComponents.WindowFilterModel {
                            activity: KWinComponents.Workspace.currentActivity
                            desktop: KWinComponents.Workspace.currentDesktop
                            screenName: root.targetScreen.name
                            windowModel: sharedWindowModel
                        }
                        delegate: KWinComponents.WindowThumbnail {
                            required property var model
                            visible: model.window.desktopWindow
                            wId: model.window.internalId
                            anchors.fill: parent
                        }
                    }
                }
            }

            Rectangle {
                anchors.fill: parent
                gradient: Gradient {
                    GradientStop { position: 0.0; color: Qt.rgba(0, 0, 0, 0.18) }
                    GradientStop { position: 0.55; color: Qt.rgba(0, 0, 0, 0.0) }
                    GradientStop { position: 1.0; color: Qt.rgba(0, 0, 0, 0.42) }
                }
            }
        }
    }

    Texture {
        id: fadeTex
        sourceItem: Rectangle {
            width: 4
            height: 256
            gradient: Gradient {
                GradientStop { position: 0.0; color: Qt.rgba(1, 1, 1, 0) }
                GradientStop { position: 0.5; color: Qt.rgba(1, 1, 1, 0) }
                GradientStop { position: 0.8; color: Qt.rgba(1, 1, 1, 0.22) }
                GradientStop { position: 1.0; color: Qt.rgba(1, 1, 1, 1) }
            }
        }
    }

    View3D {
        id: view
        anchors.fill: parent
        renderMode: root.lite ? View3D.Underlay : View3D.Offscreen

        environment: SceneEnvironment {
            backgroundMode: SceneEnvironment.Color
            clearColor: effect.configuration.BackgroundColor === undefined ? "#0b0c12" : effect.configuration.BackgroundColor
            antialiasingMode: root.lite ? SceneEnvironment.NoAA : SceneEnvironment.MSAA
            antialiasingQuality: root.lite ? SceneEnvironment.Medium : SceneEnvironment.High
        }

        PerspectiveCamera {
            id: camera
            clipNear: 10.0
            clipFar: 100000.0
            fieldOfView: 34
            eulerRotation.y: effect.azimuth
            eulerRotation.x: -root.tilt
            position: {
                const r = root.cameraRadius;
                const phi = effect.azimuth * Math.PI / 180;
                return Qt.vector3d(r * Math.sin(phi), root.cameraHeight, r * Math.cos(phi));
            }

            Model {
                readonly property real dist: 60000
                readonly property real vh: 2 * dist * Math.tan(camera.fieldOfView * Math.PI / 360) * 1.25
                visible: true
                source: "#Rectangle"
                position: Qt.vector3d(0, 0, -dist)
                scale: Qt.vector3d(vh * root.width / root.height / 100, vh / 100, 1)
                materials: PrincipledMaterial {
                    lighting: PrincipledMaterial.NoLighting
                    cullMode: Material.NoCulling
                    baseColorMap: backdropTex
                }
            }
        }

        Repeater3D {
            model: root.faceCount
            delegate: Node {
                id: face
                required property int index
                readonly property QtObject desktop: index < KWinComponents.Workspace.desktops.length ? KWinComponents.Workspace.desktops[index] : null
                readonly property real a: root.angleTick * index * Math.PI / 180
                readonly property real shade: 0.64 + 0.36 * Math.pow(root.facing(index), 0.7)
                readonly property bool seen: root.clear || root.outside(index)

                eulerRotation.y: root.angleTick * index
                position: Qt.vector3d(root.faceDistance * Math.sin(a), 0, root.faceDistance * Math.cos(a))

                Texture {
                    id: faceTex
                    generateMipmaps: !root.lite
                    mipFilter: root.lite ? Texture.None : Texture.Linear
                    sourceItem: FaceContent {
                        desktop: face.desktop
                    }
                }

                Model {
                    visible: face.seen
                    source: "#Rectangle"
                    scale: Qt.vector3d(root.width / 100, root.height / 100, 1)
                    materials: PrincipledMaterial {
                        lighting: PrincipledMaterial.NoLighting
                        cullMode: Material.NoCulling
                        alphaMode: root.clear ? PrincipledMaterial.Blend : PrincipledMaterial.Opaque
                        baseColor: Qt.rgba(face.shade, face.shade, face.shade, root.faceOpacity)
                        baseColorMap: faceTex
                    }
                }

                Model {
                    visible: face.seen && root.reflect > 0
                    source: "#Rectangle"
                    position: Qt.vector3d(0, -root.height, 0)
                    scale: Qt.vector3d(root.width / 100, -root.height / 100, 1)
                    materials: PrincipledMaterial {
                        lighting: PrincipledMaterial.NoLighting
                        cullMode: Material.NoCulling
                        alphaMode: PrincipledMaterial.Blend
                        baseColor: Qt.rgba(face.shade * 0.8, face.shade * 0.8, face.shade * 0.85, Math.max(0.004, root.reflect * Math.min(1, root.pull * 2.5)) * root.faceOpacity)
                        baseColorMap: faceTex
                        opacityMap: fadeTex
                        opacityChannel: Material.A
                    }
                }

                Node {
                    visible: root.caps && !root.clear
                    position: Qt.vector3d(0, root.height / 2, 0)

                    Model {
                        source: "#Rectangle"
                        eulerRotation.x: -90
                        position: Qt.vector3d(0, 0, -root.faceDistance / 2)
                        scale: Qt.vector3d(root.width / 100, root.faceDistance / 100, 1)
                        materials: PrincipledMaterial {
                            lighting: PrincipledMaterial.NoLighting
                            cullMode: Material.NoCulling
                            baseColor: root.capColor
                        }
                    }
                }
            }
        }
    }
}
