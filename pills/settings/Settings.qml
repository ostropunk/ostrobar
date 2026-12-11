pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io

// The settings pill's commands: the big settings view (All settings) on the focused monitor's ⚙.
//
//   qs -p ~/.config/quickshell/ostrobar ipc call settings open | toggle | close
//   qs -p ~/.config/quickshell/ostrobar ipc call settings section <section>    (theme, look, access, bar, dateTime, units, pills, apps, automations; wallpaper: the theme's)
Singleton {
    id: root
    signal openRequested(string section)   // "" = where it was last
    signal toggleRequested()
    signal closeRequested()

    IpcHandler {
        target: "settings"
        function open(): void { root.openRequested("") }
        function section(name: string): void { root.openRequested(name) }
        function toggle(): void { root.toggleRequested() }
        function close(): void { root.closeRequested() }
    }
}
