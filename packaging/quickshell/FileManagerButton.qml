import QtQuick
import QtQuick.Controls
import Quickshell

Button {
    id: launcher

    property string directory: ""
    property string executable: "file-manager"
    property string appearance: ""

    text: qsTr("Files")
    icon.source: Quickshell.iconPath("io.github.deactivated0.FileManager")

    function open() {
        const command = [launcher.executable]
        if (launcher.directory.length > 0) {
            command.push("--", launcher.directory)
        }
        if (launcher.appearance === "dark" || launcher.appearance === "light") {
            Quickshell.execDetached({
                command: command,
                environment: { FILE_MANAGER_APPEARANCE: launcher.appearance }
            })
        } else {
            Quickshell.execDetached(command)
        }
    }

    onClicked: launcher.open()
}
