// Tests for elements/Html.js (markup made and read), and that no other QML does it by hand.
//   node tests/html_test.js      (exit 1 on a failure)
const fs = require("fs"), path = require("path"), root = path.join(__dirname, "..");
const Html = new Function(fs.readFileSync(path.join(root, "elements/Html.js"), "utf8").replace(".pragma library", "")
                          + "return { escape, unescape, text };")();
let bad = 0;
function is(name, got, want) {
    const ok = got === want;
    console.log(`${ok ? "ok  " : "FAIL"} ${name}` + (ok ? "" : `: ${JSON.stringify(got)}, not ${JSON.stringify(want)}`));
    if (!ok) bad++;
}
is("escape: & < >", Html.escape("<b>a & b</b>"), "&lt;b&gt;a &amp; b&lt;/b&gt;");
is("escape: nothing there", Html.escape(undefined), "");
is("unescape: named and by number", Html.unescape("&lt;&#39;&#x2019;&quot;&apos;&nbsp;&gt;"), "<'’\"' >");
is("unescape: once, not twice", Html.unescape("&amp;lt;"), "&lt;");
is("unescape: one it doesn't know, or out of range, stays", Html.unescape("&foo; AT&T &#9999999;"), "&foo; AT&T &#9999999;");
is("there and back", Html.unescape(Html.escape("a <b> & 'c'")), "a <b> & 'c'");
is("text: tags gone, characters read", Html.text("<b>Tom</b> &amp; <a href=\"x\">Jerry</a>"), "Tom & Jerry");
is("text: lines", Html.text("<p>one</p><p>two<br/>three</p><ul><li>a</li><li>b</li></ul>"), "one\ntwo\nthree\na\nb");
is("text: an address and a sum aren't tags", Html.text("Anna <anna@example.org>: 2 < 3 > 1"), "Anna <anna@example.org>: 2 < 3 > 1");
is("text: an escaped tag is text", Html.text("&lt;b&gt;"), "<b>");
is("text: a style sheet and a comment say nothing", Html.text("<style>p { }</style><!-- x -->hi"), "hi");

// by hand elsewhere
const found = [];
(function walk(dir) {
    for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
        const p = path.join(dir, e.name), rel = path.relative(root, p);
        if (e.isDirectory()) { if (!/^(\.git|\.claude|docs|tests|devtools|node_modules)$/.test(rel)) walk(p); continue; }
        if (!/\.(qml|js)$/.test(e.name) || rel === path.join("elements", "Html.js")) continue;
        fs.readFileSync(p, "utf8").split("\n").forEach((l, i) => {
            if (/replace\(\/(&\/g, "&amp;"|&amp;\/|<\[\^>\])/.test(l)) found.push(`${rel}:${i + 1}`);
        });
    }
})(root);
is("markup by hand (elements/Html.js has it)", found.join(" "), "");
console.log(bad ? `${bad} failed` : "all passed");
process.exit(bad ? 1 : 0);
