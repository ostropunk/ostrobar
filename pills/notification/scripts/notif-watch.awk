#!/usr/bin/awk -f
# Who sent which notification, for Notifs.qml: follows the session bus (dbus-monitor, its child) and
# prints "<notification id> <pid> <parent pid> …" for every notification, so a click can find the
# window of the process that sent it (the exact kitty window Claude runs in, not just any kitty).
# A few MB standing (it replaced a Python watcher of ~35 MB). The click itself: notif-helper.py.
#
# For each Notify call it looks the sender's pid up at once (busctl; the sender may be a notify-send
# that exits once it has its id), then waits for the reply, whose next line holds the id.

# the parent of a pid, from /proc/<pid>/stat (after the name in parentheses, which may hold spaces)
function ppid(pid,    f, line, a) {
    f = "/proc/" pid "/stat"
    if ((getline line < f) <= 0) { close(f); return 0 }
    close(f)
    sub(/^.*\) /, "", line)
    split(line, a, " ")
    return a[2] + 0
}
# " <pid> <parent> <its parent> …", up to 32
function chain(pid,    out, n) {
    out = ""
    for (n = 0; pid > 1 && n < 32; n++) { out = out " " pid; pid = ppid(pid) }
    return out
}
# the pid behind a bus name; only a unique name (":1.234") goes into the command, so nothing a
# notification says ever reaches the shell
function pid_of(name,    cmd, line, f, pid) {
    if (name !~ /^:[0-9]+\.[0-9]+$/) return 0
    cmd = "busctl --user call org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus GetConnectionUnixProcessID s " name " 2>/dev/null"
    pid = 0
    if ((cmd | getline line) > 0 && split(line, f, " ") == 2 && f[1] == "u") pid = f[2] + 0
    close(cmd)
    return pid
}
# the value after "<key>=" in a dbus-monitor header line
function field(line, key) {
    if (!match(line, " " key "=[^ ]+")) return ""
    return substr(line, RSTART + length(key) + 2, RLENGTH - length(key) - 2)
}

BEGIN {
    # (setpriv: it ends with this awk, however that ends, not first at its next line into a closed pipe)
    mon = "exec setpriv --pdeathsig TERM dbus-monitor --session" \
        " \"type='method_call',interface='org.freedesktop.Notifications',member='Notify'\"" \
        " \"type='method_return',sender='org.freedesktop.Notifications'\""
    waiting = ""        # the chain of a reply we care about: its "uint32 <id>" line comes next
    n = 0               # pending calls, oldest dropped past 64
    while ((mon | getline line) > 0) {
        if (line ~ /^method call / && line ~ / member=Notify/) {
            key = field(line, "sender") SUBSEP field(line, "serial")
            pending[key] = chain(pid_of(field(line, "sender")))
            order[++n] = key
            if (n > 64) { delete pending[order[n - 64]]; delete order[n - 64] }
            waiting = ""
        } else if (line ~ /^method return /) {
            key = field(line, "destination") SUBSEP field(line, "reply_serial")
            waiting = (key in pending) ? pending[key] : ""
            delete pending[key]
        } else if (waiting != "" && match(line, /^[ \t]+uint32 [0-9]+/)) {
            split(line, f, " ")
            print f[2] waiting
            fflush()
            waiting = ""
        } else if (waiting != "") {
            waiting = ""
        }
    }
    close(mon)
}
