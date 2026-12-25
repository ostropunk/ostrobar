# bash tests/vm/mail.sh: the mail pill with a real IMAP server (dovecot, in the VM only) and made-up mail; SMTP, the keyring, the browser
# and the web are stand-ins. Needs dovecot, openssl and sudo: the server's certificate is trusted while it runs.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
SERVER_DIR=$TEST_DIR/dove; MAIL_DIR=$SERVER_DIR/home/mail
trap 'stop_bar; kill $FOCUS_RECORDER_PID $SMTP_PID $SCREEN_READER_PID 2>/dev/null; sudo doveadm -c "$SERVER_DIR/conf" stop 2>/dev/null; sudo trust anchor --remove "$SERVER_DIR/cert" 2>/dev/null; sudo rm -rf "${TEST_DIR:?}"' EXIT
# The mail in the list that the keyboard was last on
last_focused() { tail -1 "$TEST_DIR/focus" | sed 's/^said: //'; }
find_in_list() { for _ in $(seq 25); do last_focused | grep -q "$1" && break; press_key ${2:-$DOWN}; done; last_focused | grep -q "$1" && echo "ok   the list has \"$1\"" || { echo "FAIL the list has no \"$1\": $(last_focused)"; FAILED_COUNT=$((FAILED_COUNT + 1)); }; }
expect_match() { for _ in $(seq 60); do eval "$1" 2>/dev/null | grep -q -- "$2" && break; sleep 0.1; done; eval "$1" 2>/dev/null | grep -q -- "$2" && echo "ok   $3" || { echo "FAIL $3: $(eval "$1" 2>&1 | tail -5)"; FAILED_COUNT=$((FAILED_COUNT + 1)); }; }
# expect_announced TEXT COUNT NAME: a screen reader has been told exactly this so many times
expect_announced() { expect "$3" "$(wait_until "grep -c '^said: $1\$' '$TEST_DIR/focus'" "$2")" "$2"; }

# ── the server ──
mkdir -p "$SERVER_DIR/run" "$MAIL_DIR/new" "$MAIL_DIR/cur" "$MAIL_DIR/tmp" "$TEST_DIR/bin" "$TEST_DIR/sent" "$TEST_DIR/web" "$TEST_DIR/Downloads"; : >"$TEST_DIR/opened"; chmod 755 "$TEST_DIR"
openssl req -x509 -newkey rsa:2048 -nodes -keyout "$SERVER_DIR/key" -out "$SERVER_DIR/cert" -days 2 -subj /CN=localhost -addext subjectAltName=DNS:localhost 2>/dev/null
sudo trust anchor "$SERVER_DIR/cert"
cat >"$SERVER_DIR/conf" <<C
dovecot_config_version = 2.4.0
dovecot_storage_version = 2.4.0
base_dir = $SERVER_DIR/run
log_path = $SERVER_DIR/log
protocols = imap
listen = 127.0.0.1
ssl = required
ssl_server_cert_file = $SERVER_DIR/cert
ssl_server_key_file = $SERVER_DIR/key
mail_driver = maildir
mail_path = ~/mail
passdb static {
  password = secret
}
userdb static {
  fields {
    uid = $(id -u)
    gid = $(id -g)
    home = $SERVER_DIR/home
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
# deliver_mail NUMBER FROM SUBJECT [MORE HEADERS AND THE BODY]: puts a new mail in the inbox
deliver_mail() { printf 'From: %s\nTo: Me <me@example.org>\nSubject: %s\nDate: Fri, 18 Dec 2026 10:%02d:00 +0100\nMessage-ID: <%s@example.org>\n%b' "$2" "$3" "$1" "$1" "${4:-\nHello $1\n}" >"$MAIL_DIR/tmp/$1"; mv "$MAIL_DIR/tmp/$1" "$MAIL_DIR/new/$1.vm"; }
deliver_mail 1 "Ada Made-up <ada@example.org>" "Lunch" 'Cc: cy@example.org\n\nAt noon?\n\nSee https://example.org/menu for it.\n'
deliver_mail 2 "Bo <bo@example.org>" "Files" 'MIME-Version: 1.0\nContent-Type: multipart/mixed; boundary=b\n\n--b\nContent-Type: text/plain\n\nHere they are\n--b\nContent-Type: text/plain; name="notes.txt"\nContent-Disposition: attachment; filename="notes.txt"\n\nsome notes\n--b--\n'
deliver_mail 3 "News <news@example.org>" "Pictures" 'MIME-Version: 1.0\nContent-Type: text/html\n\n<h1>Big news</h1><p>Read <a href="https://example.org/more">more here</a></p><img src="https://example.org/a.png" alt="A cat"><img src="https://example.org/pixel.gif">\n'
for number in 4 5 6 7 8 9 10 11; do deliver_mail $number "Someone $number <s$number@example.org>" "Number $number"; done
sudo dovecot -c "$SERVER_DIR/conf" || cat "$SERVER_DIR/log"
python3 "$REPO/tests/vm/smtp.py" 4650 "$SERVER_DIR/cert" "$SERVER_DIR/key" "$TEST_DIR/sent" 2>"$TEST_DIR/smtp.err" & SMTP_PID=$!

# ── the stand-ins ──
cat >"$TEST_DIR/bin/secret-tool" <<K
#!/bin/sh
[ -e "$TEST_DIR/locked" ] && exit 1
[ "\$1" = lookup ] && echo secret
K
printf '#!/bin/sh\ncase "$*" in *Collection*) [ -e "%s/locked" ] && echo "b true" || echo "b false" ;; *SearchItems*) echo "aoao 1 /org/7 0" ;; *) exec /usr/bin/busctl "$@" ;; esac\n' "$TEST_DIR" >"$TEST_DIR/bin/busctl"
printf '#!/bin/sh\necho "$1" >>"%s/opened"\n' "$TEST_DIR" >"$TEST_DIR/bin/xdg-open"
# A stand-in for the web. Each address is written down, and gives a red picture.
python3 - "$TEST_DIR/web/a.png" <<'P'
import struct, sys, zlib
png_chunk = lambda kind, data: struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
row = b"\0" + b"\xc0\x50\x50" * 120
open(sys.argv[1], "wb").write(b"\x89PNG\r\n\x1a\n" + png_chunk(b"IHDR", struct.pack(">IIBBBBB", 120, 60, 8, 2, 0, 0, 0)) + png_chunk(b"IDAT", zlib.compress(row * 60)) + png_chunk(b"IEND", b""))
P
cat >"$TEST_DIR/bin/curl" <<C
#!/bin/sh
curl_config=\$(cat); echo "\$curl_config" | grep '^url' >>"$TEST_DIR/web/asked"
output_path=\$(echo "\$curl_config" | sed -n 's/^output = "\(.*\)"/\1/p'); cp "$TEST_DIR/web/a.png" "\$output_path"; printf '\\n200'
C
chmod +x "$TEST_DIR"/bin/*; export PATH=$TEST_DIR/bin:$PATH
mkdir -p "$XDG_CONFIG_HOME/aerc"; echo "XDG_DOWNLOAD_DIR=\"$TEST_DIR/Downloads\"" >"$XDG_CONFIG_HOME/user-dirs.dirs"
cat >"$XDG_CONFIG_HOME/aerc/accounts.conf" <<'A'
[Made-up]
source = imaps://me%40example.org@localhost:9930
outgoing = smtps://me%40example.org@localhost:4650
from = Me Made-up <me@example.org>
A
write_config <<<'{ "bar": { "left": ["workspaces"], "center": ["mail"], "right": [{ "notification": { "popupSeconds": 30 } }, "clock"] }, "extras": { "mail.notices": true, "mail.compose": true } }'

echo "== the tab"
: >"$TEST_DIR/locked"; record_focus; start_bar
expect "the tab says that the keyring is locked" "$(tab_text mail 0.4)" "button: Mail, The keyring is locked. Unlock it to read mail."; screenshot Virtual-1 mail-locked
rm "$TEST_DIR/locked"; ostrobar mail unlock; expect_match 'tab_text mail 0.4' "Mail, Unread · 11" "unlocked: so many are unread"
move_cursor 640 16; sleep 1; screenshot Virtual-1 mail-peek; move_cursor 900 600; sleep 0.5

echo "== the client"
ostrobar mail toggle; expect_match last_focused "Number 11" "the keyboard is in the list, on the newest"; screenshot Virtual-1 mail-list
press_key 36 36; expect_match last_focused "Number 9" "j goes down it"
find_in_list Pictures
press_key $ENTER; expect_match focused "Pictures, From: News" "Enter: the keyboard is on the mail"; expect_match focused_description "To: Me.*2026" "to whom and when is said after that"; sleep 0.5; screenshot Virtual-1 mail-html
expect "nothing is asked of the web" "$(cat "$TEST_DIR/web/asked" 2>/dev/null)" ""
move_focus_to "Show" $TAB >/dev/null; press_key $SPACE; expect_match 'cat "$TEST_DIR/web/asked"' 'a.png' "Show: its picture is fetched"; sleep 1; screenshot Virtual-1 mail-pictures
expect "and not what only tracks" "$(grep -c pixel "$TEST_DIR/web/asked")" 0
move_focus_to "more here" >/dev/null; python3 "$REPO/tests/vm/walk.py" >/dev/null; press_key 24; expect_match 'cat "$TEST_DIR/opened"' "https://example.org/more" "o opens the paragraph's link"
expect "and the card goes" "$(wait_until card_state '')" ""
# GTK crashed here: a text with a link has the keyboard, and is taken away while a screen reader is running.
for _ in 1 2; do python3 "$REPO/tests/vm/walk.py" >"$TEST_DIR/parts"; sleep 0.3; done
expect "a screen reader can ask for everything after that" "$(kill -0 $BAR_PID && [ "$(cat "$TEST_DIR/parts")" -gt 3 ] && echo yes)" yes
expect_match 'tab_text mail 0.4' "Unread · 10" "it's read"

echo "== answers"
ostrobar mail toggle; sleep 1; find_in_list Lunch
press_key $ENTER; expect_match focused "Lunch, From" "it's open"; press_key 42+19; sleep 1.2; screenshot Virtual-1 mail-reply
expect_match focused "Your mail" "R: the keyboard is in its text"
timeout 5 wtype "Yes, at noon"; press_key 29+28
expect_match 'cat "$TEST_DIR/sent/1"' "RCPT TO:<cy@example.org>" "Ctrl+Enter sends it, to all"
expect_match 'cat "$TEST_DIR/sent/1"' "Yes, at noon" "what's typed is in it"; expect_match 'cat "$TEST_DIR/sent/1"' "> At noon?" "with what it answers"
expect_match 'cat "$TEST_DIR/sent/1"' "In-Reply-To: <1@example.org>" "and which that is"
expect_match 'ls "$MAIL_DIR/.Sent/cur" "$MAIL_DIR/.Sent/new"' "vm\|[0-9]\." "it's kept among the sent ones"
expect_match 'ls "$MAIL_DIR/cur"' "^1.vm.*R" "and the mail is marked as answered"; expect_announced Sent 1 "a screen reader is told that it's sent"
move_focus_to "Add a star" $TAB >/dev/null; expect_match focused "Add a star" "the star says what it does"; press_key $SPACE; expect_match focused "Remove the star" "and then the opposite"
expect_match 'ls "$MAIL_DIR/cur"' "^1.vm.*F" "it has a star"; move_focus_to "Mark as unread" $SHIFT+$TAB >/dev/null; expect_match focused "Mark as unread" "so does the one for read"

echo "== a new one"
press_key 46; sleep 1; expect_match focused "To" "c: the keyboard is in To"
press_key 29+28; expect_announced "Add a recipient" 1 "Ctrl+Enter without a recipient: that's told"
timeout 5 wtype "made"; sleep 0.8; screenshot Virtual-1 mail-suggest; press_key $ENTER; sleep 0.5; press_key $TAB; timeout 5 wtype "Hi there"; press_key $TAB; timeout 5 wtype "Some text"; sleep 0.6; screenshot Virtual-1 mail-compose; press_key 29+28
expect_match 'cat "$TEST_DIR/sent/2"' "RCPT TO:<ada@example.org>" "a suggestion is taken"
expect_match 'cat "$TEST_DIR/sent/2"' "Subject: Hi there" "the subject"; expect_match 'cat "$TEST_DIR/sent/2"' "Some text" "and the text"
press_key 46; sleep 0.8; timeout 5 wtype "nobody@example.org"; press_key $TAB; timeout 5 wtype "Gone"; press_key $TAB 29+28; sleep 1.2; screenshot Virtual-1 mail-refused
expect_match focused "Your mail" "refused: it's still there"; expect_match 'grep "^said: " "$TEST_DIR/focus"' "nobody here" "and why is told"
press_key $ESC; expect_match focused "Save draft" "Esc asks"; screenshot Virtual-1 mail-asks; press_key $ESC; expect_match focused "Your mail" "Esc again: goes on writing"; press_key $ESC; move_focus_to "Don't save" $TAB >/dev/null; press_key $SPACE; sleep 0.6; expect "'Don't save' leaves nothing in Drafts" "$(ls "$MAIL_DIR/.Drafts/cur" 2>/dev/null | wc -l)" 0

echo "== a draft"
draft_text() { cat "$MAIL_DIR"/.Drafts/cur/* "$MAIL_DIR"/.Drafts/new/* 2>/dev/null; }; draft_count() { draft_text | grep -ac '^Message-ID: <ostrobar-draft-'; }
press_key 46; sleep 0.8; ostrobar mail toggle; sleep 1; expect "nothing written: nothing is saved" "$(draft_count)" 0
ostrobar mail toggle; sleep 0.8; press_key 46; sleep 0.8; timeout 5 wtype "dee@example.org"; press_key $TAB; timeout 5 wtype "Half done"; press_key $TAB; timeout 5 wtype "First words"; ostrobar mail toggle
expect "closed: it's saved" "$(wait_until draft_count 1)" 1; expect "with the last that was typed" "$(draft_text | grep -ac 'First words')" 1
expect "marked as a draft" "$(ls "$MAIL_DIR/.Drafts/cur" | grep -c ':2,.*D')" 1
ostrobar mail toggle; expect_match focused "Keep writing" "opened again: it asks"; expect_match focused_description "You were writing a mail.*dee@example.org.*Half done" "about which mail"; sleep 0.5; screenshot Virtual-1 mail-draft; ostrobar mail toggle; sleep 1.2; expect "not answered: still one" "$(draft_count)" 1
draft_question_count() { grep -ac "Keep writing" "$TEST_DIR/focus"; }; questions_before=$(draft_question_count); ostrobar mail toggle; expect_match '[ "$(draft_question_count)" -gt "$questions_before" ] && focused' "Keep writing" "it asks again"; press_key $SPACE; expect_match focused "Your mail" "goes on with it"; screenshot Virtual-1 mail-goes-on; move_focus_to "Subject" $SHIFT+$TAB >/dev/null; move_focus_to "Your mail" $TAB >/dev/null; timeout 5 wtype "Second words "; sleep 0.8; ostrobar mail toggle
expect_match draft_text "Second words.*First\|First.*Second words" "written more: all of it is saved again"; expect "and the old one is gone" "$(wait_until draft_count 1)" 1
stop_bar; start_bar; sleep 1.5; record_focus; ostrobar mail toggle; sleep 1.5; move_focus_to "Drafts" $SHIFT+$TAB >/dev/null; press_key $ENTER; sleep 1.2; move_focus_to "grouping: Mail" $TAB >/dev/null; expect_match last_focused "Half done" "after a restart it's in Drafts"
press_key $ENTER; expect_match focused "Your mail" "Enter goes on with it"; screenshot Virtual-1 mail-draft-again
press_key 29+28; expect_match 'cat "$TEST_DIR/sent/3"' "RCPT TO:<dee@example.org>" "it's sent"; expect_match 'cat "$TEST_DIR/sent/3"' "Second words.*First\|First.*Second words" "with all of it"
expect "and the draft is gone" "$(wait_until draft_count 0)" 0
press_key 46; sleep 0.8; timeout 5 wtype "eve@example.org"; press_key $TAB; timeout 5 wtype "Quick note"; press_key $TAB; timeout 5 wtype "To the last letter"; ydotool key 1:1 1:0; expect_match focused "Save draft" "Esc asks at once"
move_focus_to "Don't ask again" $TAB >/dev/null; press_key $SPACE; screenshot Virtual-1 mail-dont-ask; move_focus_to "Save draft" $SHIFT+$TAB >/dev/null; press_key $SPACE; expect "Save draft saves the mail in Drafts" "$(wait_until draft_count 1)" 1; expect "to the last letter" "$(draft_text | grep -ac 'To the last letter')" 1
expect_announced "Saved in Drafts" 1 "that's told"; expect_match 'cat "$CONFIG"' '"unsaved": "save"' "the answer is remembered"
press_key 46; sleep 0.8; timeout 5 wtype "eve@example.org"; press_key $TAB; timeout 5 wtype "Another"; press_key $TAB; timeout 5 wtype "Not asked"; ydotool key 1:1 1:0; expect "the next is saved without asking" "$(wait_until draft_count 2)" 2; expect "with its text" "$(draft_text | grep -ac 'Not asked')" 1
trash_count() { cat "$MAIL_DIR"/.Trash/cur/* "$MAIL_DIR"/.Trash/new/* 2>/dev/null | grep -ac "$1"; }
press_key 46; sleep 0.8; timeout 5 wtype "fay@example.org"; press_key $TAB; timeout 5 wtype "Not this"; ostrobar mail toggle; expect "a third, closed" "$(wait_until draft_count 3)" 3
ostrobar mail toggle; expect_match focused "Keep writing" "it asks"; move_focus_to "Discard" $TAB >/dev/null; press_key $SPACE; expect "Discard removes the unfinished mail from Drafts" "$(wait_until draft_count 2)" 2; expect "it's in the trash" "$(wait_until 'trash_count "Subject: Not this"' 1)" 1
press_key 46; sleep 0.8; timeout 5 wtype "gil@example.org"; press_key $TAB; timeout 5 wtype "This one"; ostrobar mail toggle; expect "a fourth, closed" "$(wait_until draft_count 3)" 3
ostrobar mail toggle; expect_match focused "Keep writing" "it asks"; move_focus_to "Save draft" $TAB >/dev/null; press_key $SPACE; sleep 1; expect "left in Drafts" "$(draft_count)" 3; expect_match focused "grouping: Mail" "and the list is there"
ostrobar mail toggle; sleep 0.6; ostrobar mail toggle; sleep 0.8; expect_match focused "grouping: Mail" "it isn't asked about any more"
move_focus_to "Inbox" $SHIFT+$TAB >/dev/null; press_key $ENTER; sleep 1; move_focus_to "grouping: Mail" $TAB >/dev/null; expect_match last_focused "Number 11" "back in the inbox"; press_key $ESC $ESC; move_cursor 900 600

echo "== files, moving"
ostrobar mail toggle; sleep 1; find_in_list Files; press_key $ENTER; expect_match focused "Files, From" "one with a file"
move_focus_to "notes.txt" $TAB >/dev/null; press_key $ENTER; expect_match 'cat "$TEST_DIR/Downloads/notes.txt"' "some notes" "it's saved"; expect_match 'cat "$TEST_DIR/opened"' "notes.txt" "and opened"
[ -n "$(card_state)" ] || ostrobar mail toggle; sleep 0.6; press_key 30; expect_match 'ls "$MAIL_DIR/.Archive/cur"' "^.*S" "a: in the archive"; expect_announced Archived 1 "that's told"; screenshot Virtual-1 mail-moved
press_key 30; expect_announced Archived 2 "and told again for the next"; press_key $UP; sleep 0.4
press_key 111; expect_match 'ls "$MAIL_DIR/.Trash/cur" "$MAIL_DIR/.Trash/new" | grep -v :$' "vm\|[0-9]" "Delete: in the trash"

echo "== filters, search"
press_key 42+22; sleep 1; screenshot Virtual-1 mail-unread; press_key 42+22; sleep 1
timeout 5 wtype /; expect_match focused "Search" "/ comes to the search"; timeout 5 wtype "big news"; press_key $ENTER; sleep 1; expect_match last_focused "Pictures" "it's found by its text"; screenshot Virtual-1 mail-search
press_key 87; sleep 0.8; screenshot Virtual-1 mail-whole; press_key 87; press_key $ESC; move_cursor 900 600

echo "== new mail"
deliver_mail 40 "Di Made-up <di@example.org>" "Just now"; sleep 2.5; screenshot Virtual-1 mail-popup
expect "it's told of" "$(timeout 5 hyprctl layers | grep -c 'ostrobar-popups')" 1
ostrobar notification reply; sleep 0.8; timeout 5 wtype "On my way"; press_key $ENTER
expect_match 'cat "$TEST_DIR/sent/4"' "On my way" "it's answered in the notification"; expect_match 'cat "$TEST_DIR/sent/4"' "RCPT TO:<di@example.org>" "to its sender"
ostrobar mail compose; sleep 1; timeout 5 wtype "to@example.org"; press_key 29+28; expect_match focused "Subject" "without a subject: the keyboard goes there"; expect_match focused_description "There is no subject" "and why is said"; screenshot Virtual-1 mail-subject; expect "it is not sent yet" "$(ls "$TEST_DIR/sent" | wc -l)" 4; press_key 29+28; expect_match 'cat "$TEST_DIR/sent/5"' "RCPT TO:<to@example.org>" "once more sends it without"
ostrobar mail compose; sleep 1; timeout 5 wtype "s@example.org"; sleep 0.6; screenshot Virtual-1 mail-suggests-below; press_key $TAB; timeout 5 wtype "Quick one"; press_key 29+28; expect_match 'cat "$TEST_DIR/sent/6"' "Subject: Quick one" "and from Subject, with all that's typed"
ostrobar mail compose; sleep 1; timeout 5 wtype "t@example.org"; press_key $TAB; timeout 5 wtype "Kept"; press_key $TAB; timeout 5 wtype "Body too"; sleep 0.8; move_focus_to "Cc" $TAB >/dev/null; press_key $SPACE; sleep 0.6; timeout 5 wtype "copy@example.org"; press_key 29+28; expect_match 'cat "$TEST_DIR/sent/7"' "RCPT TO:<copy@example.org>" "and from Cc"
expect_match 'cat "$TEST_DIR/sent/7"' "Subject: Kept" "adding Cc keeps the subject"; expect_match 'cat "$TEST_DIR/sent/7"' "Body too" "and the text"; press_key $ESC $ESC
deliver_mail 41 "Ed <ed@example.org>" "Open me"; sleep 2; ostrobar notification open; expect_match focused "Open me, From" "a click opens it"; press_key $ESC

echo "== with the client open"
ostrobar mail toggle; sleep 0.6; timeout 5 wtype /; expect_match focused "Search" "the search"; press_key 29+30 111 $ENTER; sleep 1; press_key $DOWN $UP; expect_match last_focused "Open me" "emptied: the keyboard is on the newest"
deliver_mail 42 "Flo <flo@example.org>" "By itself"; for _ in 1 2 3 4 5; do sleep 0.5; press_key $UP; last_focused | grep -q "By itself" && break; done; expect_match last_focused "By itself" "new mail comes into the list by itself"
press_key $DOWN; expect_match last_focused "Open me" "above the one the keyboard was on"; screenshot Virtual-1 mail-came
python3 "$REPO/tests/vm/reader.py" >"$TEST_DIR/reader" & SCREEN_READER_PID=$!; expect_match 'cat "$TEST_DIR/reader"' "there" "a screen reader starts"
deliver_mail 43 "Gus <gus@example.org>" "Keeps still"; for _ in $(seq 12); do focused | grep -q '+1' && break; press_key $SHIFT+$TAB; done; expect_match focused "Refresh +1" "the list keeps still for it"; screenshot Virtual-1 mail-still
press_key $SPACE; expect_match "focused | grep -v '+1'" "Refresh" "until it's asked for"; sleep 0.5; screenshot Virtual-1 mail-asked
kill $SCREEN_READER_PID; press_key $ESC; move_cursor 900 600

echo "== its memory"
memory_access() { head -c1 "/proc/$(pgrep -x "$1" | head -1)/environ" >/dev/null 2>&1 && echo open || echo closed; }
expect "another pill's can be read" "$(memory_access ostrobar-clock)" open; expect "this one's can't" "$(memory_access ostrobar-mail)" closed
file_window_count() { timeout 5 hyprctl clients -j | python3 -c 'import json, sys; print(sum("portal" in window["class"] or "zenity" in window["class"].lower() or window["title"] == "Attach files" for window in json.load(sys.stdin)))'; }
ostrobar mail compose; sleep 0.8; move_focus_to "Attach" $TAB >/dev/null; expect_match focused "Attach" "on the button"; press_key $SPACE
expect "files are still chosen in the desktop's window" "$(wait_until file_window_count 1)" 1; screenshot Virtual-1 mail-attach
expect "by the portal" "$(grep -c "portal's file chooser" "$BAR_LOG")" 0
sleep 0.5; click 60 78; expect "the file chooser's window closes" "$(wait_until file_window_count 0)" 0; sleep 0.8; expect_match focused "Attach" "and the mail is there again"; press_key $ESC; move_cursor 900 600

echo "== left while it's sent"
# write_mail TO SUBJECT TEXT: writes a new mail, with the list or a mail on the card
write_mail() { press_key 46; sleep 0.8; timeout 5 wtype "$1"; press_key $TAB; timeout 5 wtype "$2"; press_key $TAB; timeout 5 wtype "$3"; sleep 0.3; }
sent_text() { cat "$TEST_DIR"/sent/*; }
expect_match card_state '^$' "the card is closed"; ostrobar mail toggle; sleep 1; move_focus_to "grouping: Mail" $TAB >/dev/null
write_mail slow@example.org "Slow one" "The first"; press_key 29+28 $ESC; write_mail ada@example.org "While it goes" "The second"
expect_match sent_text "Slow one" "it's sent"; sleep 1; expect_match focused "Your mail" "the new one is still there"; timeout 5 wtype " goes on"; sleep 0.3; press_key 29+28
expect_match sent_text "The second goes on" "with all that was written"; sleep 1
write_mail slow-nobody@example.org "Refused late" "The third"; press_key 29+28 $ESC; write_mail ada@example.org "Meanwhile" "The fourth"
expect_match 'grep "^said: " "$TEST_DIR/focus" | tail -1' "nobody here" "refused: that's told"; expect_match focused "Your mail" "the new one stays"; press_key 29+28
expect_match sent_text "The fourth" "and is sent"; expect_match focused "Your mail" "then the refused one is there again"; sleep 0.6; screenshot Virtual-1 mail-refused-late
press_key $ESC; [[ $(focused) == "Save draft"* ]] && press_key $SPACE; expect_match draft_text "Refused late" "it can be saved"; expect_match draft_text "The third" "with its text"; press_key $ESC $ESC; move_cursor 900 600

echo "== as a service"
write_config <<<'{ "bar": { "left": ["workspaces"], "right": ["notification", "clock"] }, "services": [{ "mail": { "client": "xdg-open" } }], "extras": { "mail.compose": true } }'; sleep 2.5
: >"$TEST_DIR/opened"; ostrobar mail compose; expect_match 'cat "$TEST_DIR/opened"' "^mailto:" "compose goes to the client of the setting"
grep -iE "panick|warn:|error:|refused" "$BAR_LOG" | grep -v "Gdk" | sort | uniq -c | head
cat "$TEST_DIR/smtp.err" | tail -3
echo "$FAILED_COUNT failed"
