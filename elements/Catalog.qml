pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io

// What's in themes/ and languages/, for the ⚙ card and Theme.qml (a scheme's light / dark
// variants). Listed by one short `find` that exits, again whenever refresh() is called: the ⚙ card
// opening, a theme switch. Not Qt's FolderListModel: each of those runs a thread of its own and
// cost ~5 MB, and the card had one per scheme, on every monitor.
// The theme files themselves are read once here, for everyone, and watched: an edit shows at once.
Singleton {
    id: root

    property var themes: []         // "scheme/variant", sorted
    property var languages: []      // language codes ("sv", "en"), sorted
    property var specs: ({})        // "scheme/variant" → its file, parsed
    readonly property var schemes: [...new Set(themes.map(t => t.split("/")[0]))]
    // a scheme's variants in the order their files give ("order"): [{ variant, spec }]
    function variantsOf(scheme) {
        return themes.filter(t => t.startsWith(scheme + "/")).map(t => ({ variant: t.slice(scheme.length + 1), spec: specs[t] ?? {} }))
            .sort((a, b) => (a.spec.order ?? 99) - (b.spec.order ?? 99) || a.variant.localeCompare(b.variant));
    }
    readonly property bool ready: themes.length > 0 && themes.every(t => specs[t] !== undefined)

    function refresh() { if (!lister.running) lister.running = true }
    Component.onCompleted: refresh()

    readonly property string themesDir: Quickshell.shellPath("themes")
    // your own themes, <scheme>/<variant>.json as in themes/: one with a name the bar has too wins
    readonly property string userThemesDir: Config.configDir + "/themes"
    property var userThemes: []     // the ones from userThemesDir
    function themePath(name) { return userThemes.includes(name) ? `${userThemesDir}/${name}.json` : Quickshell.shellPath(`themes/${name}.json`) }
    readonly property string languagesDir: Quickshell.shellPath("languages")
    Process {
        id: lister
        // themes/<scheme>/<variant>.json and languages/<code>.json (themes/base.json is what themes inherit)
        command: ["find", root.themesDir, root.userThemesDir, root.languagesDir, "-mindepth", "1", "-maxdepth", "2",
                  "-name", "*.json", "-type", "f"]
        stdout: StdioCollector {
            onStreamFinished: {
                const themes = [], languages = [], own = [];
                for (const path of text.split("\n")) {
                    let m = path.startsWith(root.themesDir + "/") && /^([\w-]+)\/([\w-]+)\.json$/.exec(path.slice(root.themesDir.length + 1));
                    if (m) { themes.push(`${m[1]}/${m[2]}`); continue }
                    m = path.startsWith(root.userThemesDir + "/") && /^([\w-]+)\/([\w-]+)\.json$/.exec(path.slice(root.userThemesDir.length + 1));
                    if (m) { own.push(`${m[1]}/${m[2]}`); continue }
                    m = path.startsWith(root.languagesDir + "/") && /^([\w-]+)\.json$/.exec(path.slice(root.languagesDir.length + 1));
                    if (m) languages.push(m[1]);
                }
                for (const t of own) if (!themes.includes(t)) themes.push(t);
                themes.sort(); languages.sort(); own.sort();
                if (JSON.stringify(own) !== JSON.stringify(root.userThemes)) root.userThemes = own;
                if (JSON.stringify(themes) !== JSON.stringify(root.themes)) root.themes = themes;
                if (JSON.stringify(languages) !== JSON.stringify(root.languages)) root.languages = languages;
            }
        }
    }
    Instantiator {
        model: root.themes
        delegate: FileView {
            required property string modelData
            path: root.themePath(modelData)
            watchChanges: true
            printErrors: false
            onFileChanged: reload()
            onLoaded: {
                const s = Config.parse(text(), root.specs[modelData] ?? {}, `theme "${modelData}"`);
                root.specs = Object.assign({}, root.specs, { [modelData]: s });
            }
        }
        onObjectRemoved: (index, object) => { const s = Object.assign({}, root.specs); delete s[object.modelData]; root.specs = s }
    }
}
