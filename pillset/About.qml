// Every pill folder that's there (the bar's own in pills/, and your own, linked in from
// ~/.config/ostrobar/pills) is imported by Imports.qml next to this file, which the bar makes
// (elements/scripts/pillset.py; not in git). An install holds only the pills its config uses, so
// the list can't be fixed: a missing folder imported by name would stop the whole bar. This file
// is only here so the folder is always a module the bar can import (qs.pillset), also before
// Imports.qml is made.
import QtQuick
QtObject {}
