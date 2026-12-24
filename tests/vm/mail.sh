# bash tests/vm/mail.sh: the mail pill with a real IMAP server (dovecot, in the VM only) and made-up mail; SMTP, the keyring, the browser
# and the web are stand-ins. Needs dovecot, openssl and sudo: the server's certificate is trusted while it runs.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
D=$T/dove; M=$D/home/mail
trap 'end; kill $LISTENS $SMTP $READER 2>/dev/null; sudo doveadm -c "$D/conf" stop 2>/dev/null; sudo trust anchor --remove "$D/cert" 2>/dev/null; sudo rm -rf "${T:?}"' EXIT
soon() { for _ in $(seq 60); do [ "$(eval "$1")" = "$2" ] && break; sleep 0.1; done; eval "$1"; }
# The mail in the list that the keyboard was last on
last() { tail -1 "$T/focus" | sed 's/^said: //'; }
seek() { for _ in $(seq 25); do last | grep -q "$1" && break; key ${2:-$DOWN}; done; last | grep -q "$1" && echo "ok   the list has \"$1\"" || { echo "FAIL the list has no \"$1\": $(last)"; BAD=$((BAD + 1)); }; }
has() { for _ in $(seq 60); do eval "$1" 2>/dev/null | grep -q -- "$2" && break; sleep 0.1; done; eval "$1" 2>/dev/null | grep -q -- "$2" && echo "ok   $3" || { echo "FAIL $3: $(eval "$1" 2>&1 | tail -5)"; BAD=$((BAD + 1)); }; }
# told TEXT COUNT NAME: a screen reader has been told exactly this so many times
told() { ok "$3" "$(soon "grep -c '^said: $1\$' '$T/focus'" "$2")" "$2"; }
name() { o bar navTo mail >/dev/null; sleep 0.4; on; key $ESC; }

# ── the server ──
mkdir -p "$D/run" "$M/new" "$M/cur" "$M/tmp" "$T/bin" "$T/sent" "$T/web" "$T/Downloads"; : >"$T/opened"; chmod 755 "$T"
openssl req -x509 -newkey rsa:2048 -nodes -keyout "$D/key" -out "$D/cert" -days 2 -subj /CN=localhost -addext subjectAltName=DNS:localhost 2>/dev/null
sudo trust anchor "$D/cert"
cat >"$D/conf" <<C
dovecot_config_version = 2.4.0
dovecot_storage_version = 2.4.0
base_dir = $D/run
log_path = $D/log
protocols = imap
listen = 127.0.0.1
ssl = required
ssl_server_cert_file = $D/cert
ssl_server_key_file = $D/key
mail_driver = maildir
mail_path = ~/mail
passdb static {
  password = secret
}
userdb static {
  fields {
    uid = $(id -u)
    gid = $(id -g)
    home = $D/home
  }
}
service imap-login {
  inet_listener imap {
    port = 0
  }
  inet_listener imaps {
    port = 9930
    ssl = yes
  }
}
namespace inbox {
  inbox = yes
  separator = /
  mailbox Sent {
    auto = create
    special_use = \Sent
  }
  mailbox Drafts {
    auto = create
    special_use = \Drafts
  }
  mailbox Trash {
    auto = create
    special_use = \Trash
  }
  mailbox Archive {
    auto = create
  }
}
C
# mail NUMBER FROM SUBJECT [MORE HEADERS AND THE BODY]: puts a new mail in the inbox
mail() { printf 'From: %s\nTo: Me <me@example.org>\nSubject: %s\nDate: Fri, 18 Dec 2026 10:%02d:00 +0100\nMessage-ID: <%s@example.org>\n%b' "$2" "$3" "$1" "$1" "${4:-\nHello $1\n}" >"$M/tmp/$1"; mv "$M/tmp/$1" "$M/new/$1.vm"; }
mail 1 "Ada Made-up <ada@example.org>" "Lunch" 'Cc: cy@example.org\n\nAt noon?\n\nSee https://example.org/menu for it.\n'
mail 2 "Bo <bo@example.org>" "Files" 'MIME-Version: 1.0\nContent-Type: multipart/mixed; boundary=b\n\n--b\nContent-Type: text/plain\n\nHere they are\n--b\nContent-Type: text/plain; name="notes.txt"\nContent-Disposition: attachment; filename="notes.txt"\n\nsome notes\n--b--\n'
mail 3 "News <news@example.org>" "Pictures" 'MIME-Version: 1.0\nContent-Type: text/html\n\n<h1>Big news</h1><p>Read <a href="https://example.org/more">more here</a></p><img src="https://example.org/a.png" alt="A cat"><img src="https://example.org/pixel.gif">\n'
for n in 4 5 6 7 8 9 10 11; do mail $n "Someone $n <s$n@example.org>" "Number $n"; done
sudo dovecot -c "$D/conf" || cat "$D/log"
python3 "$REPO/tests/vm/smtp.py" 4650 "$D/cert" "$D/key" "$T/sent" 2>"$T/smtp.err" & SMTP=$!

# ── the stand-ins ──
cat >"$T/bin/secret-tool" <<K
#!/bin/sh
[ -e "$T/locked" ] && exit 1
[ "\$1" = lookup ] && echo secret
K
printf '#!/bin/sh\ncase "$*" in *Collection*) [ -e "%s/locked" ] && echo "b true" || echo "b false" ;; *SearchItems*) echo "aoao 1 /org/7 0" ;; *) exec /usr/bin/busctl "$@" ;; esac\n' "$T" >"$T/bin/busctl"
printf '#!/bin/sh\necho "$1" >>"%s/opened"\n' "$T" >"$T/bin/xdg-open"
# A stand-in for the web. Each address is written down, and gives a red picture.
python3 - "$T/web/a.png" <<'P'
import struct, sys, zlib
part = lambda kind, data: struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
row = b"\0" + b"\xc0\x50\x50" * 120
open(sys.argv[1], "wb").write(b"\x89PNG\r\n\x1a\n" + part(b"IHDR", struct.pack(">IIBBBBB", 120, 60, 8, 2, 0, 0, 0)) + part(b"IDAT", zlib.compress(row * 60)) + part(b"IEND", b""))
P
cat >"$T/bin/curl" <<C
#!/bin/sh
all=\$(cat); echo "\$all" | grep '^url' >>"$T/web/asked"
out=\$(echo "\$all" | sed -n 's/^output = "\(.*\)"/\1/p'); cp "$T/web/a.png" "\$out"; printf '\\n200'
C
chmod +x "$T"/bin/*; export PATH=$T/bin:$PATH
mkdir -p "$XDG_CONFIG_HOME/aerc"; echo "XDG_DOWNLOAD_DIR=\"$T/Downloads\"" >"$XDG_CONFIG_HOME/user-dirs.dirs"
cat >"$XDG_CONFIG_HOME/aerc/accounts.conf" <<'A'
[Made-up]
source = imaps://me%40example.org@localhost:9930
outgoing = smtps://me%40example.org@localhost:4650
from = Me Made-up <me@example.org>
A
config <<<'{ "bar": { "left": ["workspaces"], "center": ["mail"], "right": [{ "notification": { "popupSeconds": 30 } }, "clock"] }, "extras": { "mail.notices": true, "mail.compose": true } }'

echo "== the tab"
: >"$T/locked"; listen; begin
ok "locked" "$(name)" "button: Mail, The keyring is locked. Unlock it to read mail."; shot Virtual-1 mail-locked
rm "$T/locked"; o mail unlock; has name "Mail, Unread · 11" "unlocked: so many are unread"
point 640 16; sleep 1; shot Virtual-1 mail-peek; point 900 600; sleep 0.5

echo "== the client"
o mail toggle; has last "Number 11" "the keyboard is in the list, on the newest"; shot Virtual-1 mail-list
key 36 36; has last "Number 9" "j goes down it"
seek Pictures
key $ENTER; has on "Pictures, From: News" "Enter: the keyboard is on the mail"; has more "To: Me.*2026" "to whom and when is said after that"; sleep 0.5; shot Virtual-1 mail-html
ok "nothing is asked of the web" "$(cat "$T/web/asked" 2>/dev/null)" ""
reach "Show" $TAB >/dev/null; key $SPACE; has 'cat "$T/web/asked"' 'a.png' "Show: its picture is fetched"; sleep 1; shot Virtual-1 mail-pictures
ok "and not what only tracks" "$(grep -c pixel "$T/web/asked")" 0
reach "more here" >/dev/null; key 24; has 'cat "$T/opened"' "https://example.org/more" "o opens the paragraph's link"
ok "and the card goes" "$(soon open '')" ""
has name "Unread · 10" "it's read"

echo "== answers"
o mail toggle; sleep 1; seek Lunch
key $ENTER; has on "Lunch, From" "it's open"; key 42+19; sleep 1.2; shot Virtual-1 mail-reply
has on "Your mail" "R: the keyboard is in its text"
timeout 5 wtype "Yes, at noon"; key 29+28
has 'cat "$T/sent/1"' "RCPT TO:<cy@example.org>" "Ctrl+Enter sends it, to all"
has 'cat "$T/sent/1"' "Yes, at noon" "what's typed is in it"; has 'cat "$T/sent/1"' "> At noon?" "with what it answers"
has 'cat "$T/sent/1"' "In-Reply-To: <1@example.org>" "and which that is"
has 'ls "$M/.Sent/cur" "$M/.Sent/new"' "vm\|[0-9]\." "it's kept among the sent ones"
has 'ls "$M/cur"' "^1.vm.*R" "and the mail is marked as answered"; told Sent 1 "a screen reader is told that it's sent"
reach "Add a star" $TAB >/dev/null; has on "Add a star" "the star says what it does"; key $SPACE; has on "Remove the star" "and then the opposite"
has 'ls "$M/cur"' "^1.vm.*F" "it has a star"; reach "Mark as unread" $SHIFT+$TAB >/dev/null; has on "Mark as unread" "so does the one for read"

echo "== a new one"
key 46; sleep 1; has on "To" "c: the keyboard is in To"
key 29+28; told "Add a recipient" 1 "Ctrl+Enter without a recipient: that's told"
timeout 5 wtype "made"; sleep 0.8; shot Virtual-1 mail-suggest; key $ENTER; sleep 0.5; key $TAB; timeout 5 wtype "Hi there"; key $TAB; timeout 5 wtype "Some text"; sleep 0.6; shot Virtual-1 mail-compose; key 29+28
has 'cat "$T/sent/2"' "RCPT TO:<ada@example.org>" "a suggestion is taken"
has 'cat "$T/sent/2"' "Subject: Hi there" "the subject"; has 'cat "$T/sent/2"' "Some text" "and the text"
key 46; sleep 0.8; timeout 5 wtype "nobody@example.org"; key $TAB; timeout 5 wtype "Gone"; key $TAB 29+28; sleep 1.2; shot Virtual-1 mail-refused
has on "Your mail" "refused: it's still there"; has 'grep "^said: " "$T/focus"' "nobody here" "and why is told"
key $ESC; has on "Save draft" "Esc asks"; shot Virtual-1 mail-asks; key $ESC; has on "Your mail" "Esc again: goes on writing"; key $ESC; reach "Don't save" $TAB >/dev/null; key $SPACE; sleep 0.6; ok "not saved" "$(ls "$M/.Drafts/cur" 2>/dev/null | wc -l)" 0

echo "== a draft"
drafts() { cat "$M"/.Drafts/cur/* "$M"/.Drafts/new/* 2>/dev/null; }; many() { drafts | grep -ac '^Message-ID: <ostrobar-draft-'; }
key 46; sleep 0.8; o mail toggle; sleep 1; ok "nothing written: nothing is saved" "$(many)" 0
o mail toggle; sleep 0.8; key 46; sleep 0.8; timeout 5 wtype "dee@example.org"; key $TAB; timeout 5 wtype "Half done"; key $TAB; timeout 5 wtype "First words"; o mail toggle
ok "closed: it's saved" "$(soon many 1)" 1; ok "with the last that was typed" "$(drafts | grep -ac 'First words')" 1
ok "marked as a draft" "$(ls "$M/.Drafts/cur" | grep -c ':2,.*D')" 1
o mail toggle; has on "Keep writing" "opened again: it asks"; has more "You were writing a mail.*dee@example.org.*Half done" "about which mail"; sleep 0.5; shot Virtual-1 mail-draft; o mail toggle; sleep 1.2; ok "not answered: still one" "$(many)" 1
asked() { grep -ac "Keep writing" "$T/focus"; }; n=$(asked); o mail toggle; has '[ "$(asked)" -gt "$n" ] && on' "Keep writing" "it asks again"; key $SPACE; has on "Your mail" "goes on with it"; shot Virtual-1 mail-goes-on; reach "Subject" $SHIFT+$TAB >/dev/null; reach "Your mail" $TAB >/dev/null; timeout 5 wtype "Second words "; sleep 0.8; o mail toggle
has drafts "Second words.*First\|First.*Second words" "written more: all of it is saved again"; ok "and the old one is gone" "$(soon many 1)" 1
end; begin; sleep 1.5; listen; o mail toggle; sleep 1.5; reach "Drafts" $SHIFT+$TAB >/dev/null; key $ENTER; sleep 1.2; reach "grouping: Mail" $TAB >/dev/null; has last "Half done" "after a restart it's in Drafts"
key $ENTER; has on "Your mail" "Enter goes on with it"; shot Virtual-1 mail-draft-again
key 29+28; has 'cat "$T/sent/3"' "RCPT TO:<dee@example.org>" "it's sent"; has 'cat "$T/sent/3"' "Second words.*First\|First.*Second words" "with all of it"
ok "and the draft is gone" "$(soon many 0)" 0
key 46; sleep 0.8; timeout 5 wtype "eve@example.org"; key $TAB; timeout 5 wtype "Quick note"; key $TAB; timeout 5 wtype "To the last letter"; ydotool key 1:1 1:0; has on "Save draft" "Esc asks at once"
reach "Don't ask again" $TAB >/dev/null; key $SPACE; shot Virtual-1 mail-dont-ask; reach "Save draft" $SHIFT+$TAB >/dev/null; key $SPACE; ok "saved" "$(soon many 1)" 1; ok "to the last letter" "$(drafts | grep -ac 'To the last letter')" 1
told "Saved in Drafts" 1 "that's told"; has 'cat "$CONFIG"' '"unsaved": "save"' "the answer is remembered"
key 46; sleep 0.8; timeout 5 wtype "eve@example.org"; key $TAB; timeout 5 wtype "Another"; key $TAB; timeout 5 wtype "Not asked"; ydotool key 1:1 1:0; ok "the next is saved without asking" "$(soon many 2)" 2; ok "with its text" "$(drafts | grep -ac 'Not asked')" 1
trash() { cat "$M"/.Trash/cur/* "$M"/.Trash/new/* 2>/dev/null | grep -ac "$1"; }
key 46; sleep 0.8; timeout 5 wtype "fay@example.org"; key $TAB; timeout 5 wtype "Not this"; o mail toggle; ok "a third, closed" "$(soon many 3)" 3
o mail toggle; has on "Keep writing" "it asks"; reach "Discard" $TAB >/dev/null; key $SPACE; ok "discarded" "$(soon many 2)" 2; ok "it's in the trash" "$(soon 'trash "Subject: Not this"' 1)" 1
key 46; sleep 0.8; timeout 5 wtype "gil@example.org"; key $TAB; timeout 5 wtype "This one"; o mail toggle; ok "a fourth, closed" "$(soon many 3)" 3
o mail toggle; has on "Keep writing" "it asks"; reach "Save draft" $TAB >/dev/null; key $SPACE; sleep 1; ok "left in Drafts" "$(many)" 3; has on "grouping: Mail" "and the list is there"
o mail toggle; sleep 0.6; o mail toggle; sleep 0.8; has on "grouping: Mail" "it isn't asked about any more"
reach "Inbox" $SHIFT+$TAB >/dev/null; key $ENTER; sleep 1; reach "grouping: Mail" $TAB >/dev/null; has last "Number 11" "back in the inbox"; key $ESC $ESC; point 900 600

echo "== files, moving"
o mail toggle; sleep 1; seek Files; key $ENTER; has on "Files, From" "one with a file"
reach "notes.txt" $TAB >/dev/null; key $ENTER; has 'cat "$T/Downloads/notes.txt"' "some notes" "it's saved"; has 'cat "$T/opened"' "notes.txt" "and opened"
[ -n "$(open)" ] || o mail toggle; sleep 0.6; key 30; has 'ls "$M/.Archive/cur"' "^.*S" "a: in the archive"; told Archived 1 "that's told"; shot Virtual-1 mail-moved
key 30; told Archived 2 "and told again for the next"; key $UP; sleep 0.4
key 111; has 'ls "$M/.Trash/cur" "$M/.Trash/new" | grep -v :$' "vm\|[0-9]" "Delete: in the trash"

echo "== filters, search"
key 42+22; sleep 1; shot Virtual-1 mail-unread; key 42+22; sleep 1
timeout 5 wtype /; has on "Search" "/ comes to the search"; timeout 5 wtype "big news"; key $ENTER; sleep 1; has last "Pictures" "it's found by its text"; shot Virtual-1 mail-search
key 87; sleep 0.8; shot Virtual-1 mail-whole; key 87; key $ESC; point 900 600

echo "== new mail"
mail 40 "Di Made-up <di@example.org>" "Just now"; sleep 2.5; shot Virtual-1 mail-popup
ok "it's told of" "$(timeout 5 hyprctl layers | grep -c 'ostrobar-popups')" 1
o notification reply; sleep 0.8; timeout 5 wtype "On my way"; key $ENTER
has 'cat "$T/sent/4"' "On my way" "it's answered in the notification"; has 'cat "$T/sent/4"' "RCPT TO:<di@example.org>" "to its sender"
o mail compose; sleep 1; timeout 5 wtype "to@example.org"; key 29+28; has on "Subject" "without a subject: the keyboard goes there"; has more "There is no subject" "and why is said"; shot Virtual-1 mail-subject; ok "it is not sent yet" "$(ls "$T/sent" | wc -l)" 4; key 29+28; has 'cat "$T/sent/5"' "RCPT TO:<to@example.org>" "once more sends it without"
o mail compose; sleep 1; timeout 5 wtype "s@example.org"; sleep 0.6; shot Virtual-1 mail-suggests-below; key $TAB; timeout 5 wtype "Quick one"; key 29+28; has 'cat "$T/sent/6"' "Subject: Quick one" "and from Subject, with all that's typed"
o mail compose; sleep 1; timeout 5 wtype "t@example.org"; key $TAB; timeout 5 wtype "Kept"; key $TAB; timeout 5 wtype "Body too"; sleep 0.8; reach "Cc" $TAB >/dev/null; key $SPACE; sleep 0.6; timeout 5 wtype "copy@example.org"; key 29+28; has 'cat "$T/sent/7"' "RCPT TO:<copy@example.org>" "and from Cc"
has 'cat "$T/sent/7"' "Subject: Kept" "adding Cc keeps the subject"; has 'cat "$T/sent/7"' "Body too" "and the text"; key $ESC $ESC
mail 41 "Ed <ed@example.org>" "Open me"; sleep 2; o notification open; has on "Open me, From" "a click opens it"; key $ESC

echo "== with the client open"
o mail toggle; sleep 0.6; timeout 5 wtype /; has on "Search" "the search"; key 29+30 111 $ENTER; sleep 1; key $DOWN $UP; has last "Open me" "emptied: the keyboard is on the newest"
mail 42 "Flo <flo@example.org>" "By itself"; for _ in 1 2 3 4 5; do sleep 0.5; key $UP; last | grep -q "By itself" && break; done; has last "By itself" "new mail comes into the list by itself"
key $DOWN; has last "Open me" "above the one the keyboard was on"; shot Virtual-1 mail-came
python3 "$REPO/tests/vm/reader.py" >"$T/reader" & READER=$!; has 'cat "$T/reader"' "there" "a screen reader starts"
mail 43 "Gus <gus@example.org>" "Keeps still"; for _ in $(seq 12); do on | grep -q '+1' && break; key $SHIFT+$TAB; done; has on "Refresh +1" "the list keeps still for it"; shot Virtual-1 mail-still
key $SPACE; has "on | grep -v '+1'" "Refresh" "until it's asked for"; sleep 0.5; shot Virtual-1 mail-asked
kill $READER; key $ESC; point 900 600

echo "== its memory"
reads() { head -c1 "/proc/$(pgrep -x "$1" | head -1)/environ" >/dev/null 2>&1 && echo open || echo closed; }
ok "another pill's can be read" "$(reads ostrobar-clock)" open; ok "this one's can't" "$(reads ostrobar-mail)" closed
windows() { timeout 5 hyprctl clients -j | python3 -c 'import json, sys; print(sum("portal" in c["class"] or "zenity" in c["class"].lower() or c["title"] == "Attach files" for c in json.load(sys.stdin)))'; }
o mail compose; sleep 0.8; reach "Attach" $TAB >/dev/null; has on "Attach" "on the button"; key $SPACE
ok "files are still chosen in the desktop's window" "$(soon windows 1)" 1; shot Virtual-1 mail-attach
ok "by the portal" "$(grep -c "portal's file chooser" "$LOG")" 0
sleep 0.5; click 60 78; ok "closed" "$(soon windows 0)" 0; sleep 0.8; has on "Attach" "and the mail is there again"; key $ESC; point 900 600

echo "== as a service"
config <<<'{ "bar": { "left": ["workspaces"], "right": ["notification", "clock"] }, "services": [{ "mail": { "client": "xdg-open" } }], "extras": { "mail.compose": true } }'; sleep 2.5
: >"$T/opened"; o mail compose; has 'cat "$T/opened"' "^mailto:" "compose goes to the client of the setting"
grep -iE "panick|warn:|error:|refused" "$LOG" | grep -v "Gdk" | sort | uniq -c | head
grep -c "wait" "$T/smtp.err" >/dev/null; cat "$T/smtp.err" | tail -3
echo "$BAD failed"
