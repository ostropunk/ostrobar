import QtQuick
import Quickshell

// Who ostrobar is to the outside (elements/identity.json: a fork puts its own name and page there),
// for QML: the name, the project's page (OSTROBAR_CONTACT first, as elements/scripts/identity.py) and a
// User-Agent the way identity.py's user_agent() makes one.
//   Identity { id: ident }    ident.userAgent("atlas")    ident.page
Item {
    id: ident
    visible: false
    BarFile { id: file; path: Quickshell.shellPath("elements/identity.json") }
    readonly property var info: { try { return JSON.parse(file.text()) } catch (e) { return {} } }
    readonly property string name: info.name || "ostrobar"
    readonly property string page: Quickshell.env("OSTROBAR_CONTACT") || info.url || ""
    // the project's own page (identity.json's url, not a contact stand-in): its docs are there too
    readonly property string projectPage: info.url || ""
    function userAgent(part) { return name + "-" + part + (page ? ` (+${page})` : "") }
}
