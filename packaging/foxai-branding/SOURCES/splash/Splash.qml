// The start of the desktop: the fox's trail grows with each step that Plasma
// reports, on the ground of the start screen and the wallpaper.

import QtQuick
import QtQuick.Shapes
import org.kde.kirigami as Kirigami

Rectangle {
    id: root

    // Set by Plasma, from 1 to 6.
    property int stage: 0
    readonly property bool still: Kirigami.Units.longDuration <= 1
    property real way: Math.min(1, stage / 6)

    Behavior on way {
        enabled: !root.still
        NumberAnimation { duration: 700; easing.type: Easing.OutCubic }
    }

    gradient: Gradient {
        GradientStop { position: 0; color: "#101820" }
        GradientStop { position: 1; color: "#1C2A38" }
    }

    Repeater {
        model: 23
        Shape {
            id: line
            required property int index
            readonly property bool fox: index === 8
            readonly property real from: root.height * (0.70 + index * 0.0088)
            readonly property real to: root.height * (0.12 + Math.pow(index, 1.25) * 0.0138)
            anchors.fill: parent
            preferredRendererType: Shape.CurveRenderer
            ShapePath {
                strokeColor: line.fox ? "#40FF9A5C" : "#704F82B3"
                strokeWidth: Math.max(1, root.height / 1000)
                fillColor: "transparent"
                startX: -4
                startY: line.from
                PathCubic {
                    x: root.width + 4; y: line.to
                    control1X: root.width * (0.30 + line.index * 0.006); control1Y: line.from
                    control2X: root.width * (0.61 - line.index * 0.003); control2Y: line.to
                }
            }
        }
    }

    // The fox's line once more, uncovered from the left.
    Item {
        width: root.width * root.way
        height: root.height
        clip: true
        Shape {
            width: root.width
            height: root.height
            preferredRendererType: Shape.CurveRenderer
            ShapePath {
                id: bright
                readonly property real from: root.height * (0.70 + 8 * 0.0088)
                readonly property real to: root.height * (0.12 + Math.pow(8, 1.25) * 0.0138)
                strokeColor: "#FF9A5C"
                strokeWidth: Math.max(3, root.height / 300)
                fillColor: "transparent"
                startX: -4
                startY: bright.from
                PathCubic {
                    x: root.width + 4; y: bright.to
                    control1X: root.width * 0.348; control1Y: bright.from
                    control2X: root.width * 0.586; control2Y: bright.to
                }
            }
        }
    }

    Column {
        anchors.horizontalCenter: parent.horizontalCenter
        y: root.height * 0.10
        spacing: Kirigami.Units.gridUnit
        Image {
            anchors.horizontalCenter: parent.horizontalCenter
            source: "images/foxai-logo.svg"
            sourceSize: Qt.size(Kirigami.Units.gridUnit * 7, Kirigami.Units.gridUnit * 7)
        }
        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            text: "FoxAI OS"
            textFormat: Text.PlainText
            color: "white"
            font.pointSize: 22
            font.weight: Font.DemiBold
        }
    }
}
