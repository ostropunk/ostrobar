import QtQuick
import Quickshell.Io

// One question to a script, where only the newest of its kind counts (a search as you type, a route,
// a thread): a newer one stops the older, whose answer is dropped. A Process given a new command
// while it runs finishes the old run first (Quickshell): the older answer showed for a moment, and
// the newer waited for it. Made by path, so an update that brings this file can't fail on its type:
//
//   property var asks: ({})        // the questions running, by kind
//   Qt.createComponent(Quickshell.shellPath("elements/Ask.qml")).createObject(root, {
//       owner: root, kind: "search", command: [...], apply: text => { … }, failed: e => { … } })
//   asks.search?.drop()            // stop one: its answer won't come (a choice made meanwhile)
//
// (the owner, not its `asks`: an object handed to createObject is copied, and each would have its own)
//
// apply(text) gets what the script printed once it has ended; failed(e) runs when apply throws (bad
// JSON). Either way it's gone afterwards.
Process {
    id: ask
    required property QtObject owner        // its `asks` holds the newest question of each kind
    required property string kind
    property var apply: () => {}
    property var failed: () => {}

    function drop() {
        if (owner.asks[kind] === ask) delete owner.asks[kind];
        running = false;
    }
    stdout: StdioCollector { id: answer }
    onExited: {
        if (owner.asks[kind] === ask) {
            delete owner.asks[kind];
            try { apply(answer.text) } catch (e) { failed(e) }
        }
        destroy();
    }
    Component.onCompleted: {
        owner.asks[kind]?.drop();
        owner.asks[kind] = ask;
        running = true;
    }
}
