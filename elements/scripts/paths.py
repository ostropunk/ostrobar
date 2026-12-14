"""Where the bar keeps its files, as the XDG folders say (their defaults when not set): the Python
side of elements/Paths.qml, and the one place that reads XDG_*_HOME (tests/structure_test.py).

    paths.state()          ~/.local/state/ostrobar     what the bar keeps (config copies, the theme's files)
    paths.cache()          ~/.cache/ostrobar           what can be fetched or made again
    paths.data()           ~/.local/share/ostrobar     what you'd miss (pictures downloaded for you)
    paths.config("hypr")   ~/.config/hypr              a program's config; config() is ~/.config
    paths.home("data")     ~/.local/share              an XDG folder itself (cache, data, state, config)
    paths.runtime()        $XDG_RUNTIME_DIR, else /run/user/<uid>: yours alone (never /tmp)

Functions, not constants: a test sets XDG_* after importing."""
import os
from pathlib import Path

_HOMES = {"config": ("XDG_CONFIG_HOME", ".config"), "cache": ("XDG_CACHE_HOME", ".cache"),
          "data": ("XDG_DATA_HOME", ".local/share"), "state": ("XDG_STATE_HOME", ".local/state")}


def home(kind):
    var, fallback = _HOMES[kind]
    return Path(os.environ.get(var) or Path.home() / fallback)


def config(*rel):
    return home("config").joinpath(*rel)


def state(*rel):
    return home("state").joinpath("ostrobar", *rel)


def cache(*rel):
    return home("cache").joinpath("ostrobar", *rel)


def data(*rel):
    return home("data").joinpath("ostrobar", *rel)


def runtime(*rel):
    return Path(os.environ.get("XDG_RUNTIME_DIR") or f"/run/user/{os.getuid()}").joinpath(*rel)
