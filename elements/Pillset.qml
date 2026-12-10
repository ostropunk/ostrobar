pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io

// The pills that are there: the bar's own folders in pills/ (an install holds only the ones its
// config uses) and yours, from ~/.config/ostrobar/pills/<name>/. scripts/pillset.py links yours
// into pills/ and writes pillset/Imports.qml, which Quickshell needs to find them all
// (docs/explanation/architecture.md). Run at start and every 10 s: a pill folder added, removed or
// renamed shows up within that; when the list changes, the rewritten import file makes the bar
// reload. What's wrong with yours (a name the bar has already, no <Name>Pill.qml) goes to the load
// check's ⚠ (Config.problems).
// pills/catalog.json (devtools/catalog.py, in every install) lists every pill the bar has, there or
// not: a name in it whose folder isn't here isn't downloaded; one that's in neither doesn't exist.
Singleton {
    id: root

    property var catalog: ({})      // name → { description, dependencies, settings, kB, … }
    function known(name) { return Object.prototype.hasOwnProperty.call(catalog, name) }
    // a pill's new name, when it had this one before ("renamedFrom" in its <Name>Config.json), else ""
    function renamedTo(name) { return Object.keys(catalog).find(n => (catalog[n].renamedFrom ?? []).includes(name)) ?? "" }
    BarFile {
        path: Quickshell.shellPath("pills/catalog.json")
        blockLoading: false
        onLoaded: root.catalog = Config.parse(text(), root.catalog, "pills/catalog.json", this)
        onFailed: err => console.warn(`pills/catalog.json: can't read it (${err})`)
    }

    property var present: []        // every pill folder there (the bar's own and yours)
    property var pills: []          // your own, linked in
    property var problems: []       // [{ text: a bar.problem.* key, vars, file }] (Config.problem)

    // ── at the bar's start (not a reload): a slim install's pills that no layout names go
    // (pillset.py --tidy); said in one notification once the bar has reloaded without them, with the
    // packages only they wanted, to remove or keep (Installs.offerTidy). Remembered across reloads.
    PersistentProperties {
        id: persist
        reloadableId: "pillset"
        property bool tidied: false
        property string pending: ""             // what --tidy did, to say once the bar is settled
        // (restored only now, after the objects are made: not in Component.onCompleted)
        onLoaded: if (!tidied) tidy.running = true
    }
    Process {
        id: tidy
        command: ["python3", "-I", Quickshell.shellPath("elements/scripts/pillset.py"), "--tidy"]
        stdout: StdioCollector {
            onStreamFinished: {
                try {
                    const r = JSON.parse(text);
                    if (r.removed?.length || r.packages?.length) persist.pending = text;
                } catch (e) { console.warn("pillset.py --tidy:", e, text.slice(0, 200)) }
                persist.tidied = true;
            }
        }
        stderr: StdioCollector { onStreamFinished: if (text.trim()) console.warn("pillset.py --tidy:", text.trim()) }
    }
    // after a scan that rewrote nothing (no reload coming): what the tidy did, said now
    function settled(changed) {
        if (changed || !persist.pending) return;
        const r = JSON.parse(persist.pending);
        persist.pending = "";
        Installs.offerTidy(r.removed ?? [], r.packages ?? []);
    }

    Process {
        id: scan
        command: ["python3", "-I", Quickshell.shellPath("elements/scripts/pillset.py")]
        stdout: StdioCollector {
            onStreamFinished: {
                try {
                    const r = JSON.parse(text);
                    root.present = r.present ?? [];
                    root.pills = r.pills ?? [];
                    root.problems = r.problems ?? [];
                    // the import list made just now (a new clone that the installer didn't start): Quickshell
                    // doesn't watch a file it didn't find, so the bar loads again by itself, with every pill
                    if (r.created) { Quickshell.reload(false); return }
                    root.settled(r.changed);
                } catch (e) { console.warn("pillset.py:", e, text.slice(0, 200)) }
            }
        }
        stderr: StdioCollector { onStreamFinished: if (text.trim()) console.warn("pillset.py:", text.trim()) }
    }
    Timer {
        interval: 10000; repeat: true; running: persist.tidied; triggeredOnStart: true      // (after the tidy)
        onTriggered: if (!scan.running) scan.running = true
    }
}
