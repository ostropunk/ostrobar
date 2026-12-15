.pragma library
// config.json as text: read with its comments, and changed one value at a time with everything else (the
// comments, the layout) left as written. Pure: text in, text out; Config.qml reads and writes the file.
//   import "ConfigText.js" as ConfigText      (tests/configtext_test.js)
// The same edits for the scripts: elements/scripts/configtext.py.

// the line a place in the text is on (0: no such place)
function lineOf(src, at) { return at >= 0 ? src.slice(0, at).split("\n").length : 0 }

// ── reading ──
// { value } or { error: { line } }: comments and trailing commas become spaces, so a place in
// the text is the same place in the original (for the line of a mistake)
function read(src) {
    let s = "", inStr = false;
    for (let i = 0; i < src.length; i++) {
        const c = src[i];
        if (inStr) {
            s += c;
            if (c === "\\") { s += src[i + 1] ?? ""; i++ }
            else if (c === "\"") inStr = false;
        } else if (c === "/" && src[i + 1] === "/") {
            while (i < src.length && src[i] !== "\n") { s += " "; i++ }
            if (i < src.length) s += "\n";
        } else {
            if (c === "\"") inStr = true;
            s += c;
        }
    }
    s = s.replace(/,(\s*[}\]])/g, " $1");
    try { return { value: JSON.parse(s) } }
    catch (e) {
        // a new value right after one that ended (only space between): the comma before it is
        // missing, at the end of the earlier line, not where JSON noticed
        const at = errorAt(s);
        let j = at - 1;
        while (j >= 0 && " \t\n\r".includes(s[j])) j--;
        const comma = j >= 0 && /["\]}\d el]/.test(s[j]) && /["{\[\dtfn-]/.test(s[at] ?? "");
        return { error: { line: lineOf(src, comma ? j : at) || 1, comma: comma } };
    }
}
// where JSON stops making sense: the index of the first thing it can't take
function errorAt(s) {
    let i = 0;
    const ws = () => { while (i < s.length && " \t\n\r".includes(s[i])) i++ };
    const fail = () => { throw i };
    const str = () => {
        i++;
        while (i < s.length && s[i] !== "\"") { if (s[i] === "\n") fail(); i += s[i] === "\\" ? 2 : 1 }
        if (i >= s.length) fail();
        i++;
    };
    const val = () => {
        ws();
        const c = s[i];
        if (c === "{") {
            i++; ws();
            if (s[i] === "}") { i++; return }
            for (;;) {
                ws(); if (s[i] !== "\"") fail(); str(); ws();
                if (s[i] !== ":") fail(); i++; val(); ws();
                if (s[i] === ",") { i++; continue }
                if (s[i] === "}") { i++; return }
                fail();
            }
        }
        if (c === "[") {
            i++; ws();
            if (s[i] === "]") { i++; return }
            for (;;) {
                val(); ws();
                if (s[i] === ",") { i++; continue }
                if (s[i] === "]") { i++; return }
                fail();
            }
        }
        if (c === "\"") return str();
        const m = /^(true|false|null|-?\d+(\.\d+)?([eE][+-]?\d+)?)/.exec(s.slice(i, i + 40));
        if (!m) fail();
        i += m[0].length;
    };
    try { val(); ws(); return i < s.length ? i : s.length } catch (e) { return typeof e === "number" ? e : s.length }
}

// ── changing a value ──
// src with the top-level `key` set to `value` (null: taken out)
function withValue(src, key, value) {
    if (value === null || value === undefined) return withoutKey(src, key);
    // an object on one line, spaced like the rest of the file: { "a": 1, "b": 2 }
    const json = value && typeof value === "object" && !Array.isArray(value)
        ? (Object.keys(value).length ? "{ " + Object.keys(value).map(k => `${JSON.stringify(k)}: ${JSON.stringify(value[k])}`).join(", ") + " }" : "{}")
        : Array.isArray(value) && value.length && value.every(v => v && typeof v === "object")
        ? "[\n" + value.map(v => "        " + inline(v)).join(",\n") + "\n    ]"
        : Array.isArray(value) ? inline(value)       // ["clock", { "weather": { … } }]
        : JSON.stringify(value);
    return withKey(src, key, json);
}
// src with some entries of the top-level object `key` changed (Config.setMembers)
function withMembers(src, key, changes) {
    for (const name of Object.keys(changes)) src = withMember(src, key, name, changes[name]);
    const at = topLevelValue(src, key);
    return at.start >= 0 && src[at.start] === "{" && !entriesAt(src, at.start).length ? withoutKey(src, key) : src;
}
function withMember(src, key, name, value) {
    const at = topLevelValue(src, key);
    const entry = `${JSON.stringify(name)}: ${inline(value)}`;
    if (at.start < 0 || src[at.start] !== "{")
        return value === null || value === undefined ? src : withKey(src, key, `{ ${entry} }`);
    const items = entriesAt(src, at.start);
    const n = items.findIndex(it => it.key === name);
    if (value === null || value === undefined) {
        if (n < 0) return src;
        if (items.length === 1) return src.slice(0, at.start) + "{}" + src.slice(at.end);
        return withoutEntry(src, items, n);
    }
    if (n >= 0) return src.slice(0, items[n].value) + inline(value) + src.slice(items[n].end);
    if (!items.length) return src.slice(0, at.start) + `{ ${entry} }` + src.slice(at.end);
    const last = items[items.length - 1].end;
    return src.slice(0, last) + ", " + entry + src.slice(last);
}
// src with a pill's settings changed wherever it's on the bar (Config.setPill); rows of its own it
// hasn't got come from `defaultText` (config.default.json) first. null when the pill isn't on the bar
function withPill(src, defaultText, type, settings) {
    if (topLevelValue(src, "bar").start < 0) {
        const at = topLevelValue(defaultText, "bar");
        if (at.start < 0) return null;
        src = withKey(src, "bar", defaultText.slice(at.start, at.end));
    }
    const merged = old => {
        const out = Object.assign({}, old, settings);
        for (const k of Object.keys(out)) if (out[k] === null || out[k] === undefined) delete out[k];
        return out;
    };
    const edits = [];       // [start, end, text]
    const scan = (i, end) => {
        while (i < end) {
            if (src[i] === "/" && src[i + 1] === "/") { while (i < end && src[i] !== "\n") i++; continue }
            if (src[i] !== "\"") { i++; continue }
            const sEnd = stringEnd(src, i), name = JSON.parse(src.slice(i, sEnd));
            let j = sEnd; while (/\s/.test(src[j] ?? "")) j++;
            if (src[j] !== ":") {                       // a pill's name in a row or a box
                const m = merged({});
                if (name === type && Object.keys(m).length) edits.push([i, sEnd, `{ ${JSON.stringify(type)}: ${inline(m)} }`]);
                i = sEnd; continue;
            }
            let v = j + 1; while (/\s/.test(src[v] ?? "")) v++;
            const vEnd = valueEnd(src, v);
            if (name === type && src[v] === "{") {        // the pill with settings: merge
                const m = merged(read(src.slice(v, vEnd)).value ?? {});
                if (Object.keys(m).length) edits.push([v, vEnd, inline(m)]);
                else {                                    // { "x": {} } → "x"
                    let a = i - 1; while (a >= 0 && /\s/.test(src[a])) a--;
                    let b = vEnd; while (/\s/.test(src[b] ?? "")) b++;
                    if (src[a] === "{" && src[b] === "}") edits.push([a, b + 1, JSON.stringify(type)]);
                    else edits.push([v, vEnd, "{}"]);
                }
                i = vEnd;
            } else i = src[v] === "{" || src[v] === "[" ? v : vEnd;   // look inside a box's pills
        }
    };
    for (const key of ["bar", "monitors", "services"]) {
        const at = topLevelValue(src, key);
        if (at.start >= 0) scan(at.start, at.end);
    }
    if (!edits.length) return null;
    let out = src;
    for (const [s, e, text] of edits.sort((x, y) => y[0] - x[0])) out = out.slice(0, s) + text + out.slice(e);
    return out;
}
// a value on one line, as the config writes them: { "a": ["b", "c"] }
function inline(v) {
    if (Array.isArray(v)) return "[" + v.map(inline).join(", ") + "]";
    if (v && typeof v === "object") return Object.keys(v).length ? "{ " + Object.keys(v).map(k => `${JSON.stringify(k)}: ${inline(v[k])}`).join(", ") + " }" : "{}";
    return JSON.stringify(v);
}
// src without a top-level key (its comment lines too, when it stands on lines of its own)
function withoutKey(src, key) {
    const at = topLevelValue(src, key);
    if (at.start < 0) return src;
    const items = entriesAt(src, at.open), n = items.findIndex(it => it.key === key);
    if (n < 0) return src;
    if (items.length === 1) return src.slice(0, at.open) + "{\n}" + src.slice(valueEnd(src, at.open));
    return withoutEntry(src, items, n);
}
// a top-level key set to json in src (added first when it isn't there)
function withKey(src, key, json) {
    const at = topLevelValue(src, key);
    if (at.start >= 0) return src.slice(0, at.start) + json + src.slice(at.end);
    const empty = /^\s*(\/\/[^\n]*\s*)*}/.test(src.slice(at.open + 1));
    return src.slice(0, at.open + 1) + `\n    ${JSON.stringify(key)}: ${json}${empty ? "" : ","}` + src.slice(at.open + 1);
}

// ── finding a place in the text ──
// past spaces, newlines and // comments
function gap(src, i) {
    for (;;) {
        while (/\s/.test(src[i] ?? "")) i++;
        if (src[i] !== "/" || src[i + 1] !== "/") return i;
        while (i < src.length && src[i] !== "\n") i++;
    }
}
// the entries of the object or list at src[start]: [{ start, value, end, comma, key }] (comma:
// the index of the comma after it, or -1; key: the object key)
function entriesAt(src, start) {
    const out = [];
    let i = gap(src, start + 1);
    while (i < src.length && src[i] !== "}" && src[i] !== "]") {
        const e = { start: i, key: null };
        if (src[start] === "{") {
            const kEnd = stringEnd(src, i);
            e.key = JSON.parse(src.slice(i, kEnd));
            i = gap(src, gap(src, kEnd) + 1);       // past the colon
        }
        e.value = i;
        e.end = valueEnd(src, i);
        const j = gap(src, e.end);
        e.comma = src[j] === "," ? j : -1;
        out.push(e);
        i = e.comma >= 0 ? gap(src, j + 1) : j;
    }
    return out;
}
// src without items[n] and one comma: its whole lines when it stands alone on them (with the
// comment lines right above it), else just it (the last one: from the comma before it)
function withoutEntry(src, items, n) {
    const it = items[n];
    const eol = p => { const k = src.indexOf("\n", p); return k < 0 ? src.length : k };
    if (it.comma < 0) {
        let end = it.end;
        if (!src.slice(end, eol(end)).trim()) end = eol(end);
        return src.slice(0, items[n - 1].comma) + src.slice(end);
    }
    let after = it.comma + 1, ls = src.lastIndexOf("\n", it.start - 1) + 1;
    const rest = eol(after), lineEnds = !src.slice(after, rest).trim();
    if (!src.slice(ls, it.start).trim() && lineEnds) {
        while (ls > 0) {
            const prev = src.lastIndexOf("\n", ls - 2) + 1;
            if (!src.slice(prev, ls).trim().startsWith("//")) break;
            ls = prev;
        }
        return src.slice(0, ls) + src.slice(rest + 1);
    }
    if (lineEnds) {                             // the last on its line: the space before it goes
        let s = it.start;
        while (/[ \t]/.test(src[s - 1] ?? "")) s--;
        return src.slice(0, s) + src.slice(after);
    }
    while (/[ \t]/.test(src[after] ?? "")) after++;
    return src.slice(0, it.start) + src.slice(after);
}
function stringEnd(src, i) { i++; while (i < src.length && src[i] !== "\"") i += src[i] === "\\" ? 2 : 1; return i + 1 }
// the end of the value that starts at k (an object or list to its closing bracket, a string, a word)
function valueEnd(src, k) {
    if (src[k] === "\"") return stringEnd(src, k);
    if (src[k] !== "{" && src[k] !== "[") { let e = k; while (e < src.length && !/[,}\]\s]/.test(src[e])) e++; return e }
    let d = 0, e = k;
    for (; e < src.length; e++) {
        const ch = src[e];
        if (ch === "/" && src[e + 1] === "/") { while (e < src.length && src[e] !== "\n") e++; continue }
        if (ch === "\"") { e = stringEnd(src, e) - 1; continue }
        if (ch === "{" || ch === "[") d++;
        else if ((ch === "}" || ch === "]") && --d === 0) return e + 1;
    }
    return e;
}

// where the value of a top-level key is in the text: { open, start, end } (open: the outer "{";
// start -1 when the key isn't there). Walks the text
// with strings and // comments skipped, counting brackets, so keys inside "bar" don't count.
function topLevelValue(src, key) {
    let depth = 0, open = -1;
    for (let i = 0; i < src.length; i++) {
        const c = src[i];
        if (c === "/" && src[i + 1] === "/") { while (i < src.length && src[i] !== "\n") i++; continue }
        if (c === "{" && open < 0) open = i;
        if (c === "{" || c === "[") { depth++; continue }
        if (c === "}" || c === "]") { depth--; continue }
        if (c !== "\"") continue;
        let j = i + 1;
        while (j < src.length && src[j] !== "\"") j += src[j] === "\\" ? 2 : 1;
        const word = src.slice(i + 1, j);
        i = j;
        if (depth !== 1 || word !== key) continue;
        let k = j + 1;
        while (/\s/.test(src[k] ?? "")) k++;
        if (src[k] !== ":") continue;          // a value that happens to read like the key
        k++;
        while (/\s/.test(src[k] ?? "")) k++;
        let end = k;
        if (src[k] === "{" || src[k] === "[") {     // an object or list: to its closing bracket
            let d = 0;
            for (; end < src.length; end++) {
                const ch = src[end];
                if (ch === "/" && src[end + 1] === "/") { while (end < src.length && src[end] !== "\n") end++; continue }
                if (ch === "\"") { end++; while (end < src.length && src[end] !== "\"") end += src[end] === "\\" ? 2 : 1; continue }
                if (ch === "{" || ch === "[") d++;
                else if ((ch === "}" || ch === "]") && --d === 0) { end++; break }
            }
        } else if (src[k] === "\"") { end = k + 1; while (end < src.length && src[end] !== "\"") end += src[end] === "\\" ? 2 : 1; end++ }
        else while (end < src.length && !/[,}\s]/.test(src[end])) end++;
        return { open: open, start: k, end: end };
    }
    return { open: open, start: -1, end: -1 };
}
