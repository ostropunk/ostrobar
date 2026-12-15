"""A request to an outside service, one way for every script: it names the app and where its makers can
be reached (the User-Agent, as the services' terms ask), gives up after a while, and goes through
Python's own library. Nothing else in the bar opens an http address (tests/structure_test.py).

    import web
    from identity import user_agent
    UA = user_agent("weather")                                   # "ostrobar-weather (+https://…)"
    web.get_json("https://…/search", {"q": "stockholm"}, agent=UA)    # ?q=stockholm → the JSON answer
    web.text(url, agent=UA)                                           # the answer as text
    web.post_json(url, {"query": "…"}, agent=UA)                      # a JSON body → the JSON answer
    with web.request(url, agent=UA, timeout=30) as r: …               # the open answer (a download)

agent has no default: a request that doesn't say who asks is an error. headers: more of them. What goes wrong is urllib's own error (an
OSError: URLError, HTTPError, a timeout) or a ValueError (not JSON): the caller says what that means.
"""
import json
import urllib.parse
import urllib.request

TIMEOUT = 15


def request(url, params=None, *, agent, headers=None, timeout=TIMEOUT, method=None, data=None):
    """Ask url (with query params) → the open answer: close it (with)."""
    if params:
        url += "?" + urllib.parse.urlencode(params)
    req = urllib.request.Request(url, data=data, method=method, headers={"User-Agent": agent, **(headers or {})})
    return urllib.request.urlopen(req, timeout=timeout)


def text(url, params=None, **how):
    with request(url, params, **how) as r:
        return r.read().decode("utf-8")


def get_json(url, params=None, *, headers=None, **how):
    return json.loads(text(url, params, headers={"Accept": "application/json", **(headers or {})}, **how))


def post_json(url, body, *, headers=None, **how):
    return get_json(url, data=json.dumps(body).encode(), method="POST",
                    headers={"Content-Type": "application/json", **(headers or {})}, **how)
