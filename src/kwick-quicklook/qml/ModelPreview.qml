import QtQuick
import QtQuick3D
import KwickQuickLook.Model

Item {
    id: view
    required property var theme
    property real yaw: 35
    property real pitch: 20
    property real distance: 10
    property vector3d target: Qt.vector3d(0, 0, 0)
    property bool wire: false
    readonly property real fov: 30
    readonly property bool ready: modelScene.status === ModelScene.Ready

    function fitDistance() {
        return modelScene.radius / Math.sin(fov * Math.PI / 360) * 1.12
    }

    function reset() {
        yaw = 35
        pitch = 20
        target = modelScene.center
        distance = fitDistance()
    }

    function orbit(dx, dy) {
        yaw = yaw - dx * 0.4
        pitch = Math.max(-85, Math.min(85, pitch + dy * 0.4))
    }

    function pan(dx, dy) {
        const per = 2 * distance * Math.tan(fov * Math.PI / 360) / Math.max(1, v3d.height)
        const y = yaw * Math.PI / 180
        const p = pitch * Math.PI / 180
        const rx = Math.cos(y), rz = -Math.sin(y)
        const ux = -Math.sin(p) * Math.sin(y), uy = Math.cos(p), uz = -Math.sin(p) * Math.cos(y)
        target = Qt.vector3d(target.x - (dx * rx - dy * ux) * per, target.y + dy * uy * per, target.z - (dx * rz - dy * uz) * per)
    }

    function zoom(factor) {
        const fit = fitDistance()
        distance = Math.max(fit * 0.02, Math.min(fit * 20, distance * factor))
    }

    function grouped(n) {
        return Number(n).toLocaleString(Qt.locale(), "f", 0)
    }

    function measure(v) {
        const a = Math.abs(v)
        const digits = a >= 100 ? 0 : a >= 10 ? 1 : a >= 1 ? 2 : 3
        return Number(v).toLocaleString(Qt.locale(), "f", digits)
    }

    function describeSize() {
        const s = modelScene.size
        return measure(s.x) + " × " + measure(s.z) + " × " + measure(s.y) + (modelScene.unit !== "" ? " " + modelScene.unit : "")
    }

    readonly property string dimensions: ready ? describeSize() : ""

    function publish() {
        if (modelScene.status !== ModelScene.Ready) {
            theme.extraMeta = []
            return
        }
        theme.extraMeta = [
            { label: "Format", value: modelScene.format },
            { label: "Triangles", value: grouped(modelScene.triangles) },
            { label: "Vertices", value: grouped(modelScene.vertices) },
            { label: "Parts", value: grouped(modelScene.parts) },
            { label: "Size", value: describeSize() + "  (W × D × H)" },
            { label: "Load Time", value: modelScene.loadMs + " ms" },
        ]
    }

    ModelScene {
        id: modelScene
        source: ql.url
        onChanged: {
            if (modelScene.status === ModelScene.Ready)
                view.reset()
            view.publish()
        }
    }

    Rectangle {
        anchors.fill: parent
        color: view.theme.window
    }

    View3D {
        id: v3d
        anchors.fill: parent
        visible: view.ready
        camera: camera

        environment: SceneEnvironment {
            backgroundMode: SceneEnvironment.Color
            clearColor: view.theme.window
            antialiasingMode: view.theme.efficient ? SceneEnvironment.NoAA : SceneEnvironment.MSAA
            antialiasingQuality: view.theme.efficient ? SceneEnvironment.Medium : SceneEnvironment.High
            tonemapMode: SceneEnvironment.TonemapModeLinear
            lightProbe: Texture { textureData: StudioProbe {} }
            probeExposure: 0.32
            debugSettings: DebugSettings { wireframeEnabled: view.wire }
        }

        PerspectiveCamera {
            id: camera
            fieldOfView: view.fov
            clipNear: Math.max(view.distance * 0.01, modelScene.radius * 0.001)
            clipFar: view.distance + modelScene.radius * 12
            position: {
                const y = view.yaw * Math.PI / 180
                const p = view.pitch * Math.PI / 180
                return Qt.vector3d(view.target.x + view.distance * Math.cos(p) * Math.sin(y), view.target.y + view.distance * Math.sin(p), view.target.z + view.distance * Math.cos(p) * Math.cos(y))
            }
            onPositionChanged: lookAt(view.target)
        }

        DirectionalLight {
            eulerRotation: Qt.vector3d(-48, -34, 0)
            brightness: 0.85
            ambientColor: Qt.rgba(0.06, 0.06, 0.065, 1)
        }

        DirectionalLight {
            eulerRotation: Qt.vector3d(-20, 140, 0)
            brightness: 0.25
        }

        Model {
            visible: view.ready && !view.wire
            source: "#Rectangle"
            castsShadows: false
            receivesShadows: false
            pickable: false
            position: Qt.vector3d(modelScene.shadowArea.x + modelScene.shadowArea.width / 2, modelScene.floor - modelScene.radius * 0.002, modelScene.shadowArea.y + modelScene.shadowArea.height / 2)
            eulerRotation.x: -90
            scale: Qt.vector3d(modelScene.shadowArea.width / 100, modelScene.shadowArea.height / 100, 1)
            materials: PrincipledMaterial {
                lighting: PrincipledMaterial.NoLighting
                baseColor: "#ffffff"
                alphaMode: PrincipledMaterial.Blend
                depthDrawMode: Material.NeverDepthDraw
                baseColorMap: Texture {
                    textureData: MeshTexture { scene: modelScene; part: -1 }
                    flipV: true
                    minFilter: Texture.Linear
                    magFilter: Texture.Linear
                }
            }
        }

        Repeater3D {
            model: modelScene.parts
            delegate: Model {
                id: piece
                required property int index
                geometry: MeshGeometry { scene: modelScene; part: piece.index }
                materials: modelScene.vertexColors(index) ? painted : plain

                Texture {
                    id: picture
                    textureData: MeshTexture { scene: modelScene; part: piece.index }
                    generateMipmaps: true
                    mipFilter: Texture.Linear
                }

                PrincipledMaterial {
                    id: plain
                    baseColor: modelScene.color(piece.index)
                    metalness: modelScene.metalness(piece.index)
                    roughness: modelScene.roughness(piece.index)
                    opacity: modelScene.opacity(piece.index)
                    alphaMode: modelScene.opacity(piece.index) < 1 ? PrincipledMaterial.Blend : PrincipledMaterial.Opaque
                    baseColorMap: modelScene.textured(piece.index) ? picture : null
                    cullMode: Material.NoCulling
                }

                DefaultMaterial {
                    id: painted
                    vertexColorsEnabled: true
                    diffuseColor: modelScene.color(piece.index)
                    specularAmount: 0.15
                    specularRoughness: 0.4
                    cullMode: Material.NoCulling
                }
            }
        }
    }

    Text {
        anchors.centerIn: parent
        visible: modelScene.status === ModelScene.Loading
        text: "Loading model…"
        color: view.theme.secondary
        font.family: view.theme.sans
        font.pixelSize: 14
    }

    Text {
        anchors.centerIn: parent
        width: parent.width - 60
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.Wrap
        visible: modelScene.status === ModelScene.Error
        text: modelScene.error !== "" ? modelScene.error : "This model can't be previewed"
        color: view.theme.secondary
        font.family: view.theme.sans
        font.pixelSize: 14
    }

    DragHandler {
        id: orbitDrag
        target: null
        acceptedButtons: Qt.LeftButton
        acceptedModifiers: Qt.NoModifier
        maximumPointCount: 1
        property point last
        onActiveChanged: last = centroid.position
        onCentroidChanged: {
            if (!active)
                return
            view.orbit(centroid.position.x - last.x, centroid.position.y - last.y)
            last = centroid.position
        }
    }

    DragHandler {
        target: null
        acceptedButtons: Qt.RightButton | Qt.MiddleButton
        property point last
        onActiveChanged: last = centroid.position
        onCentroidChanged: {
            if (!active)
                return
            view.pan(centroid.position.x - last.x, centroid.position.y - last.y)
            last = centroid.position
        }
    }

    DragHandler {
        target: null
        acceptedButtons: Qt.LeftButton
        acceptedModifiers: Qt.ShiftModifier
        property point last
        onActiveChanged: last = centroid.position
        onCentroidChanged: {
            if (!active)
                return
            view.pan(centroid.position.x - last.x, centroid.position.y - last.y)
            last = centroid.position
        }
    }

    PinchHandler {
        target: null
        property real lastScale: 1
        property point last
        onActiveChanged: {
            lastScale = activeScale
            last = centroid.position
        }
        onActiveScaleChanged: {
            if (activeScale > 0 && lastScale > 0)
                view.zoom(lastScale / activeScale)
            lastScale = activeScale
        }
        onCentroidChanged: {
            if (!active)
                return
            view.pan(centroid.position.x - last.x, centroid.position.y - last.y)
            last = centroid.position
        }
    }

    WheelHandler {
        acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
        onWheel: event => {
            const d = event.pixelDelta.y !== 0 ? event.pixelDelta.y * 2 : event.angleDelta.y
            view.zoom(Math.pow(0.9985, d))
        }
    }

    TapHandler {
        acceptedButtons: Qt.LeftButton
        onDoubleTapped: view.reset()
    }

    Shortcut { sequence: "W"; onActivated: view.wire = !view.wire }
    Shortcut { sequences: ["R", "0", "Home"]; onActivated: view.reset() }
    Shortcut { sequences: ["+", "="]; onActivated: view.zoom(0.85) }
    Shortcut { sequence: "-"; onActivated: view.zoom(1 / 0.85) }

    Rectangle {
        id: hud
        visible: view.ready
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        anchors.bottomMargin: 16
        height: view.theme.touch ? 52 : 36
        width: Math.min(parent.width - 24, row.implicitWidth + 16)
        radius: height / 2
        color: view.theme.dark ? Qt.rgba(0.16, 0.16, 0.17, 0.88) : Qt.rgba(1, 1, 1, 0.94)
        border.width: 1
        border.color: view.theme.hairline

        Row {
            id: row
            anchors.centerIn: parent
            spacing: 4
            ToolGlyph {
                id: wireBtn
                theme: view.theme
                anchors.verticalCenter: parent.verticalCenter
                icon: view.wire ? "solid" : "wireframe"
                tipAbove: true
                tip: view.wire ? "Show Solid (W)" : "Show Wireframe (W)"
                onClicked: view.wire = !view.wire
            }
            ToolGlyph {
                id: resetBtn
                theme: view.theme
                anchors.verticalCenter: parent.verticalCenter
                icon: "reset"
                tipAbove: true
                tip: "Reset View (R)"
                onClicked: view.reset()
            }
            Text {
                anchors.verticalCenter: parent.verticalCenter
                width: Math.min(implicitWidth, Math.max(40, hud.width - 16 - wireBtn.width - resetBtn.width - 8))
                leftPadding: 6
                rightPadding: 8
                text: view.grouped(modelScene.triangles) + " triangles  ·  " + view.dimensions
                color: view.theme.secondary
                font.family: view.theme.sans
                font.pixelSize: 11
                font.features: { "tnum": 1 }
                elide: Text.ElideRight
                renderType: Text.NativeRendering
            }
        }
    }

    Component.onDestruction: theme.extraMeta = []
}
