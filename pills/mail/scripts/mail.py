#!/usr/bin/env python3
"""Mail backend for ostrobar (Mail.qml / MailWidget.qml).

A long-running process that talks JSON lines with the bar:
  bar → stdin   {"id": 7, "cmd": "list", "folder": "INBOX", "offset": 0}
  stdout → bar  {"id": 7, "ok": true, "data": {...}}     answer to a request
                {"event": "status" | "unread" | "changed" | "open", ...}

The account is read from aerc's ~/.config/aerc/accounts.conf (first account): IMAP
source, SMTP outgoing, From and the password command. The password itself comes from the
Secret Service (KeePassXC), stored with
    secret-tool store --label="Gmail (ostrobar)" service ostrobar-mail account <imap user>
so there's no GPG prompt: at start this waits until KeePassXC is unlocked. Only a manual
unlock (click on the lock in the bar) falls back to aerc's password command (`pass`).

Two IMAP connections: one for the bar's requests, one sitting in IDLE on the inbox, so
new mail shows up at once. New mail is also posted as a desktop notification (the bar is
the notification daemon) with Open and an inline Reply that sends straight from here.

Commands: folders, list, unread, get, draft, send, flag, move, attachment, contacts, forget, unlock
"""
import argparse
import configparser
import datetime as dt
import email
import email.policy
import email.utils
import html
import imaplib
import json
import mimetypes
import os
import queue
import re
import smtplib
import ssl
import socket
import struct
import subprocess
import sys
import threading
import time
from email.message import EmailMessage
from html.parser import HTMLParser
from urllib.parse import unquote, urlparse

ATTACH_LIMIT = 25 * 1024 * 1024    # Gmail's limit for a mail's attachments
BAR_DIR = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..")
LANG_DIR = os.path.join(BAR_DIR, "languages")
sys.path.insert(0, os.path.join(BAR_DIR, "elements", "scripts"))
from ostrobar import loads  # noqa: E402  (the bar's JSON: // comments)
import secretservice  # noqa: E402  (the keyring: elements/scripts/secretservice.py)


def load_strings(lang):
    """the bar's translations for a language: languages/<lang>.json "strings" (JSON with // comments)"""
    if not re.fullmatch(r"[A-Za-z][A-Za-z_-]*", lang or ""):
        return {}
    try:
        with open(os.path.join(LANG_DIR, lang + ".json"), encoding="utf-8") as f:
            src = f.read()
    except OSError:
        return {}
    try:
        return loads(src).get("strings", {})
    except ValueError as e:
        log(f"languages/{lang}.json:", e)
        return {}

POLICY = email.policy.default
OUT = threading.Lock()

# --socket mode: the bar connects over a Unix socket, so this process (and the password it got
# from KeePassXC) outlives bar reloads. Events go to every connected bar, replies to the asker.
SOCKET_MODE = False
CLIENTS = []
LAST_STATUS = None      # sent to a bar that (re)connects


def emit(obj, to=None):
    global LAST_STATUS
    if obj.get("event") == "status":
        LAST_STATUS = obj
    line = json.dumps(obj, ensure_ascii=False) + "\n"
    with OUT:
        if not SOCKET_MODE:
            sys.stdout.write(line)
            sys.stdout.flush()
            return
        for c in ([to] if to is not None else list(CLIENTS)):
            try:
                c.sendall(line.encode())
            except OSError:
                drop_client(c)


def respond(rid, obj):
    """A reply to one request: rid is the request id, or (client, id) in --socket mode."""
    if isinstance(rid, tuple):
        client, rid = rid
        emit(dict(obj, id=rid), to=client)
    else:
        emit(dict(obj, id=rid))


def drop_client(c):
    if c in CLIENTS:
        CLIENTS.remove(c)
    try:
        c.close()
    except OSError:
        pass


def serve(path, jobs, idle_exit=60):
    """Listen on `path`; exit when another instance already does, or after `idle_exit` seconds
    without any bar connected (the bar was quit, not just reloaded)."""
    srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    mask = os.umask(0o077)                   # the socket is ours only from the start, not after a chmod
    try:
        srv.bind(path)
    except OSError:
        probe = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        try:
            probe.connect(path)
            sys.exit(0)                      # already running: the bar connects to that one
        except OSError:
            os.unlink(path)                  # left over from a crash
            srv.bind(path)
        finally:
            probe.close()
    os.umask(mask)
    os.chmod(path, 0o600)
    srv.listen(4)

    def reader(c):
        try:
            for line in c.makefile("r", encoding="utf-8"):
                try:
                    req = json.loads(line)
                except ValueError:
                    continue
                if req.get("cmd") == "_hello":           # a bar (re)connected: where are we?
                    if LAST_STATUS:
                        emit(LAST_STATUS, to=c)
                    continue
                jobs.put((req, (c, req.get("id"))))
        except OSError:
            pass
        with OUT:
            drop_client(c)

    def accept():
        while True:
            c, _ = srv.accept()
            # a stuck bar mustn't block the others: time out *sending* only (settimeout would
            # also end the read loop after 10 quiet seconds and drop the connection)
            c.setsockopt(socket.SOL_SOCKET, socket.SO_SNDTIMEO, struct.pack("ll", 10, 0))
            with OUT:
                CLIENTS.append(c)
            threading.Thread(target=reader, args=(c,), daemon=True).start()

    # this script changed (the bar was updated): go, so the bar starts the new one (it outlives the
    # bar's own restarts, so nothing else would replace it; the password comes from the keyring again)
    me = os.path.abspath(__file__)
    def stamp():
        try:
            return os.stat(me).st_mtime_ns
        except OSError:
            return None
    started = stamp()

    def idle():
        alone = 0
        while True:
            time.sleep(5)
            alone = alone + 5 if not CLIENTS else 0
            if stamp() != started:
                log("updated: exiting so the bar starts the new version")
            if alone >= idle_exit or stamp() != started:
                try:
                    os.unlink(path)
                except OSError:
                    pass
                os._exit(0)
    threading.Thread(target=accept, daemon=True).start()
    threading.Thread(target=idle, daemon=True).start()


def log(*a):
    print("mail.py:", *a, file=sys.stderr, flush=True)


# ───────────────────────── account ─────────────────────────
class Account:
    def __init__(self):
        cfg = configparser.ConfigParser(interpolation=None)
        cfg.read(os.path.expanduser("~/.config/aerc/accounts.conf"))
        if not cfg.sections():
            raise RuntimeError("no account in ~/.config/aerc/accounts.conf")
        a = cfg[cfg.sections()[0]]
        src = urlparse(a["source"])
        out = urlparse(a["outgoing"])
        self.user = unquote(src.username or "")
        self.imap_host, self.imap_port = src.hostname, src.port or 993
        self.smtp_user = unquote(out.username or self.user)
        # smtps:// is TLS from the start (465); smtp:// is STARTTLS (587), as aerc reads them
        self.smtp_starttls = out.scheme.startswith("smtp") and not out.scheme.startswith("smtps")
        self.smtp_host, self.smtp_port = out.hostname, out.port or (587 if self.smtp_starttls else 465)
        self.cred_cmd = a.get("source-cred-cmd", "")
        self.from_ = a.get("from", self.user)
        self.addr = email.utils.parseaddr(self.from_)[1].lower() or self.user.lower()
        self.password = None

    @staticmethod
    def keyring_open():
        """Is there an unlocked Secret Service collection? Asking for a secret while KeePassXC is
        locked (or has no database open) pops up its unlock dialog, so the automatic retries
        check this first and stay quiet until you've unlocked KeePassXC yourself."""
        def prop(path, iface, name):
            r = subprocess.run(["busctl", "--user", "get-property", "org.freedesktop.secrets", path, iface, name],
                               capture_output=True, text=True, timeout=5)
            return r.stdout.strip() if r.returncode == 0 else ""
        try:
            cols = re.findall(r'"(/[^"]+)"', prop("/org/freedesktop/secrets", "org.freedesktop.Secret.Service", "Collections"))
            return any(prop(c, "org.freedesktop.Secret.Collection", "Locked") == "b false" for c in cols)
        except (OSError, subprocess.TimeoutExpired):
            return False

    def from_keyring(self, wait):
        """The password from the Secret Service (KeePassXC); None if it isn't there (yet)."""
        return secretservice.secret("ostrobar-mail", self.user, wait)

    def unlock(self, prompt=False):
        pw = self.from_keyring(wait=60) if prompt or self.keyring_open() else None
        if pw is None and prompt and self.cred_cmd:      # last resort: aerc's command (may ask for a GPG passphrase)
            r = subprocess.run(["sh", "-c", self.cred_cmd], capture_output=True, text=True, timeout=120)
            if r.returncode != 0 or not r.stdout.strip():
                raise RuntimeError((r.stderr.strip().splitlines() or ["the password command failed"])[-1])
            pw = r.stdout.splitlines()[0]
        if pw is None:
            raise RuntimeError("waiting for KeePassXC")
        self.password = pw


# ───────────────────────── helpers ─────────────────────────
def imap_utf7_decode(s):
    """Folder names come in IMAP's modified UTF-7 ("Skr&AOQ-p" → "Skräp")."""
    def dec(m):
        b = m.group(1)
        if b == "":
            return "&"
        b = b.replace(",", "/")
        b += "=" * (-len(b) % 4)
        import base64
        return base64.b64decode(b).decode("utf-16-be")
    return re.sub(r"&([^-]*)-", dec, s)


def quote(name):
    return '"' + name.replace("\\", "\\\\").replace('"', '\\"') + '"'


def addr_list(value):
    return [{"name": n, "addr": a} for n, a in email.utils.getaddresses([str(value or "")]) if a]


def to_ms(datestr):
    try:
        return int(email.utils.parsedate_to_datetime(datestr).timestamp() * 1000)
    except (TypeError, ValueError, IndexError):
        return 0


class HtmlText(HTMLParser):
    """Good-enough HTML → text for mail bodies: paragraphs, lists, links as "text (url)"."""
    BLOCK = {"p", "div", "tr", "table", "h1", "h2", "h3", "h4", "h5", "h6", "ul", "ol",
             "blockquote", "section", "article", "header", "footer", "hr"}
    SKIP = {"script", "style", "head", "title"}

    def __init__(self, images=None, links=None):
        super().__init__(convert_charrefs=True)
        self.out, self.skip, self.href, self.atext = [], 0, None, []
        self.images = images      # a list to collect <img> into (marker \ue000n\ue001 in the text), or None
        self.links = links        # a list to collect link targets into (\ue002n\ue003text\ue004), or None:
                                  # then links are written out as "text (url)" (used for quoting in replies)
        self.astart = 0

    def handle_starttag(self, tag, attrs):
        if tag in self.SKIP:
            self.skip += 1
        elif tag == "br":
            self.out.append("\n")
        elif tag in self.BLOCK:
            self.out.append("\n\n" if tag in ("p", "h1", "h2", "h3", "blockquote") else "\n")
        elif tag == "li":
            self.out.append("\n• ")
        elif tag in ("td", "th"):
            self.out.append("  ")
        elif tag == "a":
            self.href = dict(attrs).get("href")
            self.atext = []
            self.astart = len(self.out)
        elif tag == "img":
            a = dict(attrs)
            alt, src = (a.get("alt") or "").strip(), (a.get("src") or "").strip()
            dim = lambda v: int(v) if v and re.fullmatch(r"\d+(px)?", v.strip()) and v.strip().rstrip("px").isdigit() else 0
            w, h = dim(a.get("width")), dim(a.get("height"))
            tracker = (0 < w <= 2 or 0 < h <= 2) or re.search(r"(?i)(track|pixel|beacon|/open[/.?]|spacer)", src)
            if self.images is not None and src and not tracker and src.startswith(("http", "cid:", "data:image/")):
                self.images.append({"src": src, "w": w, "h": h, "alt": alt})
                self.out.append(f"\ue000{len(self.images) - 1}\ue001")
            elif alt and not tracker:
                self.out.append(f"[{alt}]")

    def handle_endtag(self, tag):
        if tag in self.SKIP:
            self.skip = max(0, self.skip - 1)
        elif tag in self.BLOCK or tag == "li":
            self.out.append("\n")
        elif tag == "a" and self.href:
            text = "".join(self.atext).strip()
            usable = self.href.startswith(("http", "mailto:"))
            if self.links is not None:
                inner = re.sub(r"\s*\n\s*", " ", "".join(self.out[self.astart:])).strip()
                # a link whose text is itself an address shows that address (the honest one)
                if usable and inner and "://" not in inner and not re.fullmatch(r"[\w.+-]+@[\w.-]+", inner):
                    self.links.append(self.href)
                    self.out[self.astart:] = [f"\ue002{len(self.links) - 1}\ue003{inner}\ue004"]
            elif usable and self.href.rstrip("/") not in text:
                self.out.append(f" ({self.href})")
            self.href = None

    def handle_data(self, data):
        if self.skip:
            return
        data = re.sub(r"\s+", " ", data)
        self.out.append(data)
        if self.href is not None:
            self.atext.append(data)

    def text(self):
        t = "".join(self.out)
        t = re.sub(r"[ \t ]+\n", "\n", t)
        t = re.sub(r"\n[ \t ]+", "\n", t)
        t = re.sub(r"\n{3,}", "\n\n", t)
        return t.strip()


def html_to_text(s, images=None, links=None):
    p = HtmlText(images, links)
    try:
        p.feed(s)
        p.close()
    except Exception:
        return re.sub(r"<[^>]+>", "", s)
    return p.text()


def body_of(msg):
    plain = msg.get_body(preferencelist=("plain",))
    if plain is not None:
        try:
            return plain.get_content()
        except (LookupError, ValueError):
            pass
    rich = msg.get_body(preferencelist=("html",))
    if rich is not None:
        try:
            return html_to_text(rich.get_content())
        except (LookupError, ValueError):
            pass
    return ""


def img_size(data):
    """(width, height) of a PNG / GIF / JPEG / WebP, or (0, 0)."""
    import struct
    try:
        if data[:8] == b"\x89PNG\r\n\x1a\n":
            return struct.unpack(">II", data[16:24])
        if data[:6] in (b"GIF87a", b"GIF89a"):
            return struct.unpack("<HH", data[6:10])
        if data[:4] == b"RIFF" and data[8:12] == b"WEBP":
            if data[12:16] == b"VP8X":
                return (int.from_bytes(data[24:27], "little") + 1, int.from_bytes(data[27:30], "little") + 1)
            if data[12:16] == b"VP8 ":
                w, h = struct.unpack("<HH", data[26:30])
                return (w & 0x3FFF, h & 0x3FFF)
            if data[12:16] == b"VP8L":
                b = int.from_bytes(data[21:25], "little")
                return ((b & 0x3FFF) + 1, ((b >> 14) & 0x3FFF) + 1)
        if data[:2] == b"\xff\xd8":
            i = 2
            while i < len(data) - 9:
                if data[i] != 0xFF:
                    i += 1
                    continue
                marker, length = data[i + 1], struct.unpack(">H", data[i + 2:i + 4])[0]
                if marker in (0xC0, 0xC1, 0xC2, 0xC3, 0xC5, 0xC6, 0xC7, 0xC9, 0xCA, 0xCB, 0xCD, 0xCE, 0xCF):
                    h, w = struct.unpack(">HH", data[i + 5:i + 9])
                    return (w, h)
                i += 2 + length
    except (struct.error, IndexError):
        pass
    return (0, 0)


IMG_CACHE = os.path.join(os.environ.get("XDG_CACHE_HOME", os.path.expanduser("~/.cache")), "ostrobar-mail")


def cache_images_cleanup():
    """Pictures from opened mail are kept a week."""
    try:
        cutoff = time.time() - 7 * 86400
        for f in os.listdir(IMG_CACHE):
            path = os.path.join(IMG_CACHE, f)
            if os.path.getmtime(path) < cutoff:
                os.remove(path)
    except OSError:
        pass


def rich_body_of(msg, key):
    """Body for the reading pane: (text with image markers, images, gallery).
    images  [{src, w, h, alt, remote}]  placed in the text as \ue000n\ue001
    gallery [{src, w, h, name}]         attached pictures the text doesn't show itself
    Local pictures (inline cid: / attached) are written to ~/.cache/ostrobar-mail; remote ones
    are only listed — the bar loads them when you ask (they're often trackers)."""
    os.makedirs(IMG_CACHE, exist_ok=True)
    os.chmod(IMG_CACHE, 0o700)           # pictures from your mail: yours only
    parts = {}           # content-id → (path, w, h)
    pics = []            # (path, w, h, name, cid)
    for i, part in enumerate(msg.walk()):
        if part.is_multipart() or part.get_content_maintype() != "image":
            continue
        data = part.get_payload(decode=True) or b""
        if not data or len(data) > 25_000_000:
            continue
        ext = (part.get_content_subtype() or "img").replace("jpeg", "jpg").replace("svg+xml", "svg")
        path = os.path.join(IMG_CACHE, f"{re.sub(r'[^A-Za-z0-9]', '_', key)}-{i}.{ext}")
        if not os.path.exists(path):
            with open(path, "wb") as f:
                f.write(data)
        w, h = img_size(data)
        cid = (part.get("Content-ID") or "").strip().strip("<>")
        if cid:
            parts[cid] = (path, w, h)
        pics.append((path, w, h, part.get_filename() or "", cid))

    images, links, used = [], [], set()
    rich = msg.get_body(preferencelist=("html",))
    html_src = ""
    if rich is not None:
        try:
            html_src = rich.get_content()
        except (LookupError, ValueError):
            html_src = ""
    plain = msg.get_body(preferencelist=("plain",))
    # the HTML version when there's no plain text, or when it has pictures the plain one can't show
    if html_src and (plain is None or re.search(r"(?i)<img\b", html_src)):
        text = html_to_text(html_src, images, links)
        for im in images:
            if im["src"].startswith("cid:"):
                hit = parts.get(im["src"][4:])
                if hit:
                    im.update(src="file://" + hit[0], w=im["w"] or hit[1], h=im["h"] or hit[2], remote=False)
                    used.add(hit[0])
                else:
                    im.update(src="", remote=False)
            elif im["src"].startswith("data:"):
                im["remote"] = False
            else:
                im["remote"] = True
    else:
        text = body_of(msg)
    gallery = [{"src": "file://" + p, "w": w, "h": h, "name": n} for p, w, h, n, cid in pics if p not in used]
    return text, images, gallery, links


def attachments_of(msg):
    out = []
    for i, part in enumerate(msg.walk()):
        if part.is_multipart():
            continue
        name = part.get_filename()
        disp = part.get_content_disposition()
        if not name and disp != "attachment":
            continue
        payload = part.get_payload(decode=True) or b""
        out.append({"index": i, "name": name or f"del-{i}", "type": part.get_content_type(), "size": len(payload)})
    return out


# ───────────────────────── IMAP ─────────────────────────
class Imap:
    def __init__(self, acct):
        self.acct = acct
        self.conn = None
        self.selected = None     # (folder, readonly)
        self.gmail = False       # Gmail's own extensions (X-GM-EXT-1): its search words, Sent filed by itself

    def connect(self):
        # a context of our own: imaplib's default checks no certificate (anyone on the way could
        # read the password)
        c = imaplib.IMAP4_SSL(self.acct.imap_host, self.acct.imap_port, ssl_context=ssl.create_default_context(), timeout=60)
        c.login(self.acct.user, self.acct.password)
        self.gmail = "X-GM-EXT-1" in (c.capabilities or ())
        self.conn, self.selected = c, None
        return c

    def close(self):
        try:
            if self.conn:
                self.conn.logout()
        except Exception:
            pass
        self.conn, self.selected = None, None

    def run(self, fn):
        """fn(conn) with one reconnect if the connection dropped."""
        for attempt in (0, 1):
            try:
                if self.conn is None:
                    self.connect()
                return fn(self.conn)
            except (imaplib.IMAP4.abort, OSError, EOFError):
                self.close()
                if attempt:
                    raise

    def select(self, c, folder, readonly=True):
        # a read-write select is good for both; only downgrade when nothing is selected
        if self.selected and self.selected[0] == folder and (readonly or not self.selected[1]):
            return int(self.count)
        typ, data = c.select(quote(folder), readonly=readonly)
        if typ != "OK":
            raise RuntimeError(f"can't open {folder}: {data[0].decode(errors='replace') if data else ''}")
        self.selected = (folder, readonly)
        self.count = int(data[0] or 0)
        return self.count


LIST_RE = re.compile(r'^\((?P<flags>[^)]*)\) (?:"(?P<delim>[^"]*)"|NIL) (?P<name>.+)$')
ROLES = {"\\Inbox": "inbox", "\\All": "all", "\\Sent": "sent", "\\Drafts": "drafts", "\\Junk": "junk",
         "\\Trash": "trash", "\\Flagged": "flagged", "\\Important": "important"}
ROLE_ORDER = ["inbox", "flagged", "important", "sent", "drafts", "all", "junk", "trash"]
HEADER_FIELDS = "FROM TO CC SUBJECT DATE MESSAGE-ID CONTENT-TYPE"


class Mail:
    def __init__(self, acct, lang, state_dir):
        self.acct = acct
        self.strings = load_strings(lang)
        self.imap = Imap(acct)
        self.folders = []
        self.cache = {}      # (folder, uid) → parsed message (last few)
        self.contacts_path = os.path.join(state_dir, "mail-contacts.json")
        try:
            with open(self.contacts_path) as f:
                self.contacts = json.load(f)
        except (OSError, ValueError):
            self.contacts = {}
        self.contacts_dirty = False

    def t(self, s, *args):
        """text for the bar, in its language (languages/<lang>.json); %1, %2 … filled from args"""
        r = self.strings.get(s) or s
        for i, a in enumerate(args):
            r = r.replace(f"%{i + 1}", str(a))
        return r

    # ── folders ──
    def role_folder(self, role):
        if role == "inbox":
            return "INBOX"
        for f in self.folders or self.cmd_folders({})["folders"]:
            if f["role"] == role:
                return f["name"]
        raise RuntimeError(f"no {role} folder")

    def cmd_folders(self, req):
        def fn(c):
            typ, data = c.list()
            folders = []
            for raw in data or []:
                if raw is None:
                    continue
                line = raw.decode(errors="replace") if isinstance(raw, bytes) else str(raw)
                m = LIST_RE.match(line)
                if not m:
                    continue
                flags = m["flags"].split()
                if "\\Noselect" in flags or "\\NonExistent" in flags:
                    continue
                name = m["name"].strip()
                if name.startswith('"'):
                    name = name[1:-1].replace('\\"', '"').replace("\\\\", "\\")
                role = "inbox" if name.upper() == "INBOX" else next((ROLES[f] for f in flags if f in ROLES), "")
                label = imap_utf7_decode(name)
                delim = m["delim"] or "/"
                if role == "inbox":
                    label = self.t("Inbox")
                elif label.startswith("[Gmail]" + delim):
                    label = label[len("[Gmail]") + 1:]
                folders.append({"name": name, "label": label, "role": role, "unread": 0})
            # unread counts: inbox and the user's own labels (not All Mail, Trash…)
            for f in folders:
                if f["role"] in ("inbox", "") or f["role"] == "drafts":
                    try:
                        typ, d = c.status(quote(f["name"]), "(UNSEEN)")
                        m = re.search(rb"UNSEEN (\d+)", d[0] or b"")
                        f["unread"] = int(m[1]) if m else 0
                    except imaplib.IMAP4.error:
                        pass
            folders.sort(key=lambda f: (ROLE_ORDER.index(f["role"]) if f["role"] in ROLE_ORDER else 99, f["label"].lower()))
            return folders
        self.folders = self.imap.run(fn)
        return {"folders": self.folders}

    def unread_count(self):
        # SEARCH, not STATUS: STATUS on the selected mailbox may be out of date (Gmail's often is)
        def fn(c):
            self.imap.select(c, "INBOX")
            return len(self.search(c, ["UNSEEN"]))
        return self.imap.run(fn)

    # ── message lists ──
    def envelopes(self, c, uids):
        if not uids:
            return []
        typ, data = c.uid("FETCH", ",".join(uids), f"(UID FLAGS RFC822.SIZE BODY.PEEK[HEADER.FIELDS ({HEADER_FIELDS})])")
        out = {}
        for item in data or []:
            if not isinstance(item, tuple):
                continue
            meta = item[0].decode(errors="replace")
            uid = re.search(r"UID (\d+)", meta)
            if not uid:
                continue
            flags = re.search(r"FLAGS \(([^)]*)\)", meta)
            flags = flags[1].split() if flags else []
            h = email.message_from_bytes(item[1], policy=POLICY)
            frm = addr_list(h.get("From"))
            for a in frm + addr_list(h.get("To")) + addr_list(h.get("Cc")):
                self.remember(a)
            out[uid[1]] = {
                "uid": uid[1],
                "from": frm[0] if frm else {"name": "", "addr": ""},
                "to": addr_list(h.get("To")),
                "subject": str(h.get("Subject") or ""),
                "date": to_ms(h.get("Date")),
                "seen": "\\Seen" in flags,
                "flagged": "\\Flagged" in flags,
                "answered": "\\Answered" in flags,
                "attachment": str(h.get("Content-Type") or "").lower().startswith("multipart/mixed"),
            }
        return [out[u] for u in uids if u in out]

    def search(self, c, criteria):
        typ, data = c.uid("SEARCH", *criteria)
        return [u.decode() for u in (data[0] or b"").split()]

    # the list's filters: IMAP search criteria (any server), and the same as Gmail search words
    FILTERS = {
        "all":        ([], ""),
        "unread":     (["UNSEEN"], " is:unread"),
        "starred":    (["FLAGGED"], " is:starred"),
        # (as the list marks one: a multipart/mixed message, envelopes() "attachment")
        "attachment": (["HEADER", "Content-Type", "multipart/mixed"], " has:attachment"),
    }

    def cmd_list(self, req):
        folder = req.get("folder") or "INBOX"
        q = (req.get("query") or "").strip()
        offset, limit = int(req.get("offset", 0)), int(req.get("limit", 60))
        # "filter": all | unread | starred | attachment ("unread": true, the older way, still works)
        crit, raw = self.FILTERS.get(req.get("filter") or ("unread" if req.get("unread") else "all"), self.FILTERS["all"])

        def fn(c):
            if q and self.imap.gmail:      # Gmail: its search words, over all mail
                folder_ = self.role_folder("all")
                self.imap.select(c, folder_)
                c.literal = (q + raw).encode()
                uids = self.search(c, ["CHARSET", "UTF-8", "X-GM-RAW"])
            elif q:                         # any other server: the words in the open folder (IMAP TEXT)
                folder_ = folder
                n = self.imap.select(c, folder_)
                c.literal = q.encode()
                uids = self.search(c, ["CHARSET", "UTF-8"] + crit + ["TEXT"]) if n else []
            else:
                folder_ = folder
                n = self.imap.select(c, folder_)
                uids = self.search(c, crit or ["ALL"]) if n else []
            uids.sort(key=int, reverse=True)
            page = uids[offset:offset + limit]
            return {"folder": folder_, "query": q, "total": len(uids), "offset": offset,
                    "messages": self.envelopes(c, page)}
        r = self.imap.run(fn)
        self.save_contacts()
        return r

    def cmd_unread(self, req):
        def fn(c):
            self.imap.select(c, "INBOX")
            uids = self.search(c, ["UNSEEN"])
            uids.sort(key=int, reverse=True)
            return {"messages": self.envelopes(c, uids[:int(req.get("limit", 8))]), "total": len(uids)}
        return self.imap.run(fn)

    # ── one message ──
    def fetch(self, folder, uid, peek=True):
        key = (folder, str(uid))
        if key in self.cache:
            return self.cache[key]

        def fn(c):
            self.imap.select(c, folder, readonly=peek)
            typ, data = c.uid("FETCH", str(uid), "(FLAGS BODY.PEEK[])" if peek else "(FLAGS BODY[])")
            for item in data or []:
                if isinstance(item, tuple):
                    return item
            raise RuntimeError(self.t("the message is gone"))
        meta, raw = self.imap.run(fn)
        msg = email.message_from_bytes(raw, policy=POLICY)
        self.cache[key] = msg
        if len(self.cache) > 12:
            self.cache.pop(next(iter(self.cache)))
        return msg

    def cmd_get(self, req):
        folder, uid = req["folder"], str(req["uid"])
        self.cache.pop((folder, uid), None)
        msg = self.fetch(folder, uid, peek=False)        # opening it marks it read
        body, images, gallery, links = rich_body_of(msg, f"{folder}-{uid}")
        if len(body) > 200_000:
            body = body[:200_000] + "\n\n…"

        def flags(c):
            typ, data = c.uid("FETCH", uid, "(FLAGS)")
            m = re.search(rb"FLAGS \(([^)]*)\)", data[0] or b"") if data and data[0] else None
            return m[1].decode().split() if m else []
        fl = self.imap.run(flags)
        return {
            "folder": folder, "uid": uid,
            "subject": str(msg.get("Subject") or ""),
            "from": (addr_list(msg.get("From")) or [{"name": "", "addr": ""}])[0],
            "to": addr_list(msg.get("To")), "cc": addr_list(msg.get("Cc")),
            "date": to_ms(msg.get("Date")),
            "body": body,
            "images": images,
            "gallery": gallery,
            "links": links,
            "attachments": attachments_of(msg),
            "flagged": "\\Flagged" in fl, "seen": True,
        }

    def cmd_draft(self, req):
        """A reply / reply-all / forward, ready for the compose form."""
        kind, folder, uid = req["kind"], req["folder"], str(req["uid"])
        msg = self.fetch(folder, uid)
        subj = str(msg.get("Subject") or "")
        frm = addr_list(msg.get("Reply-To")) or addr_list(msg.get("From"))
        date = msg.get("Date")
        try:
            when = email.utils.parsedate_to_datetime(date).astimezone().strftime("%Y-%m-%d %H:%M")
        except (TypeError, ValueError, IndexError):
            when = str(date or "")
        sender = addr_list(msg.get("From"))
        who = (sender[0]["name"] or sender[0]["addr"]) if sender else "?"
        body = body_of(msg)
        fmt = lambda l: ", ".join(email.utils.formataddr((a["name"], a["addr"])) for a in l)
        if kind == "forward":
            fwd = self.t("Forwarded message")
            head = (f"\n\n---------- {fwd} ----------\n"
                    f"{self.t('From')}: {fmt(sender)}\n{self.t('Date')}: {when}\n"
                    f"{self.t('Subject')}: {subj}\n{self.t('To')}: {fmt(addr_list(msg.get('To')))}\n\n")
            return {"to": "", "cc": "", "subject": subj if re.match(r"(?i)^(fwd?|vb):", subj) else "Fwd: " + subj,
                    "body": head + body, "inReplyTo": "", "references": "", "replyUid": "", "replyFolder": ""}
        mine = self.acct.addr
        to = [a for a in frm if a["addr"].lower() != mine] or frm
        cc = []
        if kind == "replyall":
            seen = {a["addr"].lower() for a in to} | {mine}
            for a in addr_list(msg.get("To")) + addr_list(msg.get("Cc")):
                if a["addr"].lower() not in seen:
                    seen.add(a["addr"].lower())
                    cc.append(a)
        wrote = self.t("On %1, %2 wrote:", when, who)
        quoted = "\n".join("> " + l if l else ">" for l in body.splitlines())
        mid = str(msg.get("Message-ID") or "")
        refs = (str(msg.get("References") or "") + " " + mid).strip()
        return {"to": fmt(to), "cc": fmt(cc),
                "subject": subj if re.match(r"(?i)^(re|sv):", subj) else "Re: " + subj,
                "body": f"\n\n{wrote}\n{quoted}\n", "inReplyTo": mid, "references": refs,
                "replyUid": uid, "replyFolder": folder}

    def cmd_send(self, req):
        to = [a for a in email.utils.getaddresses([req.get("to", "")]) if a[1]]
        cc = [a for a in email.utils.getaddresses([req.get("cc", "")]) if a[1]]
        if not to and not cc:
            raise RuntimeError(self.t("no recipient"))
        m = EmailMessage()
        m["From"] = self.acct.from_
        if to:
            m["To"] = ", ".join(email.utils.formataddr(a) for a in to)
        if cc:
            m["Cc"] = ", ".join(email.utils.formataddr(a) for a in cc)
        m["Subject"] = req.get("subject", "")
        m["Date"] = email.utils.formatdate(localtime=True)
        m["Message-ID"] = email.utils.make_msgid(domain=self.acct.addr.split("@")[-1])
        if req.get("inReplyTo"):
            m["In-Reply-To"] = req["inReplyTo"]
            m["References"] = req.get("references") or req["inReplyTo"]
        m.set_content(req.get("body", ""))
        total = 0
        for path in req.get("attachments") or []:      # files from the compose view's picker
            try:
                with open(path, "rb") as f:
                    data = f.read()
            except OSError as e:
                raise RuntimeError(self.t("can't read %1: %2", os.path.basename(path), e.strerror))
            total += len(data)
            if total > ATTACH_LIMIT:
                raise RuntimeError(self.t("the attachments are over 25 MB"))
            ctype, enc = mimetypes.guess_type(path)
            if not ctype or enc:            # unknown, or compressed (.tar.gz): plain bytes
                ctype = "application/octet-stream"
            main, sub = ctype.split("/", 1)
            m.add_attachment(data, maintype=main, subtype=sub, filename=os.path.basename(path))
        if self.acct.smtp_starttls:
            s = smtplib.SMTP(self.acct.smtp_host, self.acct.smtp_port, timeout=60)
            s.starttls(context=ssl.create_default_context())
        else:
            s = smtplib.SMTP_SSL(self.acct.smtp_host, self.acct.smtp_port, context=ssl.create_default_context(), timeout=60)
        with s:
            s.login(self.acct.smtp_user, self.acct.password)
            s.send_message(m)
        if not self.imap.gmail:      # (Gmail files it under Sent by itself; other servers don't)
            try:
                sent = self.role_folder("sent")
                self.imap.run(lambda c: c.append(quote(sent), "(\\Seen)", imaplib.Time2Internaldate(time.time()), m.as_bytes()))
            except Exception as e:
                log("sent, but couldn't save it in Sent:", e)
        for n, a in to + cc:
            self.remember({"name": n, "addr": a}, 3)
        self.save_contacts()
        if req.get("replyUid"):
            try:
                self.store(req["replyFolder"], [req["replyUid"]], "\\Answered", True)
            except Exception as e:
                log("couldn't mark answered:", e)
        return {"sent": True}

    # ── organise ──
    def store(self, folder, uids, flag, on):
        def fn(c):
            self.imap.select(c, folder, readonly=False)
            c.uid("STORE", ",".join(map(str, uids)), "+FLAGS" if on else "-FLAGS", f"({flag})")
        self.imap.run(fn)

    def cmd_flag(self, req):
        flag = {"seen": "\\Seen", "flagged": "\\Flagged"}[req["flag"]]
        self.store(req["folder"], req["uids"], flag, bool(req["on"]))
        return {}

    def cmd_move(self, req):
        folder, uids, to = req["folder"], ",".join(map(str, req["uids"])), req["to"]

        def fn(c):
            self.imap.select(c, folder, readonly=False)
            trash = self.role_folder("trash")
            if to == "trash" and folder == trash:      # already in the trash: delete for good
                c.uid("STORE", uids, "+FLAGS", "(\\Deleted)")
                c.expunge()
            elif to == "inbox":
                c.uid("MOVE", uids, "INBOX")
            else:   # archive = out of the inbox, into All Mail (Gmail keeps the other labels)
                c.uid("MOVE", uids, quote(self.role_folder("all" if to == "archive" else to)))
        self.imap.run(fn)
        for u in req["uids"]:
            self.cache.pop((folder, str(u)), None)
        return {}

    def cmd_attachment(self, req):
        msg = self.fetch(req["folder"], str(req["uid"]))
        part = next((p for i, p in enumerate(msg.walk()) if i == int(req["index"])), None)
        if part is None:
            raise RuntimeError("no such attachment")
        name = os.path.basename(part.get_filename() or f"bilaga-{req['index']}")
        try:
            folder = subprocess.run(["xdg-user-dir", "DOWNLOAD"], capture_output=True, text=True).stdout.strip()
        except OSError:
            folder = ""
        folder = folder or os.path.expanduser("~/Downloads")
        os.makedirs(folder, exist_ok=True)
        base, ext = os.path.splitext(name)
        path, n = os.path.join(folder, name), 1
        while os.path.exists(path):
            path, n = os.path.join(folder, f"{base} ({n}){ext}"), n + 1
        with open(path, "wb") as f:
            f.write(part.get_payload(decode=True) or b"")
        if req.get("open"):
            subprocess.Popen(["xdg-open", path], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
        return {"path": path}

    # ── address book (everyone seen in mail you've opened lists of, most used first) ──
    def remember(self, a, weight=1):
        addr = a["addr"].lower()
        if not addr or addr == self.acct.addr or "noreply" in addr or "no-reply" in addr:
            return
        c = self.contacts.get(addr, {"name": "", "n": 0})
        c["n"] += weight
        if a["name"]:
            c["name"] = a["name"]
        self.contacts[addr] = c
        self.contacts_dirty = True

    def save_contacts(self):
        if not self.contacts_dirty:
            return
        try:
            tmp = self.contacts_path + ".tmp"
            with open(tmp, "w") as f:
                json.dump(self.contacts, f, ensure_ascii=False)
            os.replace(tmp, self.contacts_path)
            self.contacts_dirty = False
        except OSError as e:
            log("contacts:", e)

    def cmd_forget(self, req):
        """What it learned (the addresses) and the pictures kept: gone (⚙ → Privacy → Forget everything)."""
        self.contacts = {}
        self.contacts_dirty = True
        self.save_contacts()
        if os.path.isdir(IMG_CACHE):
            for f in os.listdir(IMG_CACHE):
                try:
                    os.remove(os.path.join(IMG_CACHE, f))
                except OSError:
                    pass
        return {}

    def cmd_contacts(self, req):
        top = sorted(self.contacts.items(), key=lambda kv: -kv[1]["n"])[:800]
        return {"contacts": [{"addr": a, "name": c["name"]} for a, c in top]}


# ───────────────────────── new mail: IDLE + notifications ─────────────────────────
class Watcher(threading.Thread):
    def __init__(self, mail, jobs):
        super().__init__(daemon=True)
        self.mail, self.jobs = mail, jobs
        self.imap = Imap(mail.acct)
        self.last_uid = None

    def check(self, c):
        self.imap.selected = None
        self.imap.select(c, "INBOX")
        # SEARCH, not STATUS: STATUS on the selected mailbox (this one, in IDLE) may be out of date
        unseen = set(self.mail.search(c, ["UNSEEN"]))
        emit({"event": "unread", "count": len(unseen)})
        typ, d = c.uid("SEARCH", "ALL")
        uids = [int(u) for u in (d[0] or b"").split()]
        top = max(uids, default=0)
        if self.last_uid is None:
            self.last_uid = top
            return
        if top > self.last_uid:
            new = [str(u) for u in uids if u > self.last_uid]
            self.last_uid = top
            fresh = [u for u in new if u in unseen]
            for env in self.mail.envelopes(c, fresh[-5:]):
                self.jobs.put(({"cmd": "_notify", "env": env}, None))
        emit({"event": "changed", "folder": "INBOX"})

    def run(self):
        while True:
            try:
                c = self.imap.connect()
                self.check(c)
                while True:
                    changed = False
                    with c.idle(duration=20 * 60) as idler:
                        for typ, data in idler:
                            if typ in ("EXISTS", "EXPUNGE", "FETCH", "RECENT"):
                                changed = True
                                break
                    # also re-check every 20 min (some changes never get pushed)
                    self.check(c)
            except Exception as e:
                log("idle:", repr(e))
                self.imap.close()
                time.sleep(30)


class Notifier:
    """Posts new mail to the notification daemon (ostrobar) and handles Open / inline Reply.

    Over D-Bus with jeepney (pure Python, ~0.5 MB; python-jeepney), not GLib's library, which cost
    this always-running process ~12 MB. Without jeepney there are no new-mail notifications (the
    bar's mail pill still shows the unread count)."""

    PATH, NAME = "/org/freedesktop/Notifications", "org.freedesktop.Notifications"

    def __init__(self, mail, jobs):
        self.mail, self.jobs = mail, jobs
        self.ids = {}           # notification id → envelope
        self.lock = threading.Lock()
        try:
            from jeepney import DBusAddress
            from jeepney.io.blocking import open_dbus_connection
        except ImportError:
            log("notify: python-jeepney isn't installed: no new-mail notifications")
            self.conn = None
            return
        try:
            self.conn = open_dbus_connection(bus="SESSION")
        except Exception as e:
            log("notify:", repr(e))
            self.conn = None
            return
        self.addr = DBusAddress(self.PATH, bus_name=self.NAME, interface=self.NAME)
        threading.Thread(target=self.listen, daemon=True).start()

    def post(self, env):
        if self.conn is None:
            return
        from jeepney import new_method_call
        frm = env["from"]
        t = self.mail.t
        hints = {"desktop-entry": ("s", "ostrobar-mail"),
                 "category": ("s", "email.arrived"),
                 "x-kde-reply-placeholder-text": ("s", t("Reply to %s…", "Svara %s…") % (frm["name"] or frm["addr"]))}
        msg = new_method_call(self.addr, "Notify", "susssasa{sv}i", (
            t("Mail", "E-post"), 0, "mail-unread",
            frm["name"] or frm["addr"], env["subject"] or t("(no subject)", "(inget ämne)"),
            ["default", t("Open", "Öppna"), "inline-reply", t("Reply", "Svara")], hints, -1))
        try:
            with self.lock:
                reply = self.conn.send_and_get_reply(msg, timeout=5)
            self.ids[reply.body[0]] = env
        except Exception as e:
            log("notify:", repr(e))

    def listen(self):
        """The buttons on our notifications: ActionInvoked (Open) and NotificationReplied (Reply)."""
        from jeepney import MatchRule, HeaderFields, message_bus
        from jeepney.io.blocking import open_dbus_connection, Proxy
        rule = MatchRule(type="signal", interface=self.NAME, path=self.PATH)
        while True:
            try:
                conn = open_dbus_connection(bus="SESSION")
                Proxy(message_bus, conn).AddMatch(rule)
                with conn.filter(rule) as signals:
                    while True:
                        msg = conn.recv_until_filtered(signals)
                        self.on_signal(msg.header.fields.get(HeaderFields.member), msg.body)
            except Exception as e:
                log("notify listen:", repr(e))
                time.sleep(30)

    def on_signal(self, signal, body):
        if len(body) < 2:
            return
        nid, arg = body[0], body[1]
        env = self.ids.get(nid)
        if env is None:
            return
        if signal == "ActionInvoked" and arg == "default":
            emit({"event": "open", "folder": "INBOX", "uid": env["uid"]})
        elif signal == "NotificationReplied":
            self.jobs.put(({"cmd": "_quickreply", "uid": env["uid"], "text": arg}, None))


# ───────────────────────── main loop ─────────────────────────
def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--lang", default="sv")
    ap.add_argument("--state", default=os.path.expanduser("~/.local/state/quickshell"))
    ap.add_argument("--socket", help="serve the bar on this Unix socket instead of stdin/stdout")
    args = ap.parse_args()
    os.makedirs(args.state, exist_ok=True)
    global SOCKET_MODE
    jobs = queue.Queue()
    if args.socket:
        SOCKET_MODE = True
        # detached from the bar: errors go to a log file instead of the bar's log
        log_fd = os.open(os.path.join(args.state, "mail.log"), os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
        os.dup2(log_fd, 2)
        serve(args.socket, jobs)

    try:
        acct = Account()
    except Exception as e:
        # in the bar's language when the languages/ file has it ("no account in …")
        emit({"event": "status", "state": "error", "error": load_strings(args.lang).get(str(e)) or str(e)})
        if SOCKET_MODE:
            time.sleep(30)          # long enough for the bar to (re)connect and show the error
        return
    mail = Mail(acct, args.lang, args.state)
    threading.Thread(target=cache_images_cleanup, daemon=True).start()
    notifier = Notifier(mail, jobs)

    started = threading.Event()

    def unlock(prompt=False):
        if acct.password is not None:
            return True
        emit({"event": "status", "state": "unlocking"})
        try:
            acct.unlock(prompt)
            mail.imap.connect()
            mail.cmd_folders({})
        except Exception as e:
            acct.password = None
            emit({"event": "status", "state": "locked", "error": str(e)})
            return False
        emit({"event": "status", "state": "ready", "address": acct.addr, "gmail": mail.imap.gmail})
        if not started.is_set():
            started.set()
            Watcher(mail, jobs).start()
        return True

    def auto_unlock():          # no prompts of our own: just wait for KeePassXC
        while acct.password is None:
            if unlock():
                return
            time.sleep(20)

    def reader():
        for line in sys.stdin:
            try:
                req = json.loads(line)
            except ValueError:
                continue
            jobs.put((req, req.get("id")))
        os._exit(0)          # the bar went away
    if not SOCKET_MODE:
        threading.Thread(target=reader, daemon=True).start()

    threading.Thread(target=auto_unlock, daemon=True).start()
    while True:
        req, rid = jobs.get()
        cmd = req.get("cmd", "")
        try:
            if cmd == "_lang":              # the bar's language changed
                mail.strings = load_strings(req.get("lang", ""))
                continue
            if cmd == "unlock":
                data = {"ok": unlock(prompt=True)}
            elif acct.password is None:
                raise RuntimeError("locked")
            elif cmd == "_notify":
                notifier.post(req["env"])
                continue
            elif cmd == "_quickreply":
                d = mail.cmd_draft({"kind": "reply", "folder": "INBOX", "uid": req["uid"]})
                d["body"] = req["text"] + d["body"]
                mail.cmd_send(d)
                continue
            else:
                fn = getattr(mail, "cmd_" + cmd, None)
                if fn is None:
                    raise RuntimeError(f"unknown command {cmd}")
                data = fn(req)
            if rid is not None and (not isinstance(rid, tuple) or rid[1] is not None):
                respond(rid, {"ok": True, "data": data})
            if cmd in ("flag", "move", "get"):
                try:
                    emit({"event": "unread", "count": mail.unread_count()})
                except Exception:
                    pass
        except Exception as e:
            log(cmd, repr(e))
            if rid is not None and (not isinstance(rid, tuple) or rid[1] is not None):
                respond(rid, {"ok": False, "error": str(e) or e.__class__.__name__})
            elif cmd == "_quickreply":
                emit({"event": "error", "error": mail.t("Couldn't send the reply: %1", e)})


if __name__ == "__main__":
    main()
