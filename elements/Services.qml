pragma Singleton
import QtQuick
import Quickshell

// Services: a pill's backend running without the pill on the bar (config.json "services"). A pill is
// its backend (the active part: what it receives and answers through Share, what it keeps, alarms,
// mail) and its view (the pill on the bar). Its <Name>Config.json says what the backend gives and
// which singletons it is:
//     "service": { "backends": ["Alarm"], "gives": ["Alarms from \"Send to…\" (an event: its alarm)"] }
// For each pill in "services" whose folder is there, the bar makes those singletons once (a singleton
// starts when something uses it: on the bar, its pill does). A backend reads its own settings
// (Config.settingsOf), so it needs nothing from the pill. What it does while no pill shows it: only
// what's asked of it (a question, a parcel) and what's about time (an alarm, new mail), never polling
// for a view (elements/Seen.qml stays empty for it).
Singleton {
    id: root

    property var started: []        // the pills whose backends run here: [type]
    readonly property var wanted: Config.services.map(p => p.type).filter(t => Pillset.present.includes(t))
    onWantedChanged: Qt.callLater(start)
    Component.onCompleted: Qt.callLater(start)

    property var holders: ({})      // type → the object that keeps its singletons in use
    function start() {
        for (const type of wanted) {
            if (holders[type]) continue;
            const backends = (Config.pillService(type)?.backends ?? []).filter(b => /^[A-Z][A-Za-z0-9]*$/.test(b));
            if (!backends.length) continue;     // gives nothing (the load check says so)
            try {
                holders[type] = Qt.createQmlObject(`import QtQuick\nimport qs.pills.${type}\nQtObject {\n`
                    + backends.map((b, i) => `    readonly property var b${i}: ${b}\n`).join("") + "}", root, `services/${type}`);
            } catch (e) {
                console.warn(`services: "${type}" couldn't start (${e.qmlErrors?.map(x => x.message).join("; ") ?? e})`);
                Config.reportPill(type, String(e.qmlErrors?.[0]?.message ?? e));
                continue;
            }
        }
        // (taken out of "services": its backend stays until the next start, like a pill taken off the bar)
        started = Object.keys(holders);
    }
}
