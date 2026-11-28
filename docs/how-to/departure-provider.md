# Add a departure-board provider

The departure board gets its data from a provider: one Python file in
`pills/departures/scripts/providers/`. To add one (a city's or a country's public transport):

1. Copy `providers/sl.py` (the model) to `providers/<name>.py` and change its requests. It has
   `INFO` (the name, the `credits` the card shows as the service's terms ask, how often it may be
   asked in `refresh`, and `"identify": True` if the terms want a contact in every request) and three
   functions, `departures(stop)`, `search(query)` and `trip(origin, dest, when, mode)`, which return
   the same shapes as SL's. `get(url, params, headers)` makes the requests.
2. Add `"<name>"` to `PROVIDERS` in `scripts/departures.py`.
3. Test it on its own: `python3 -I scripts/departures.py <name> search --query "…"`, then
   `departures --stop <id>` and `trip --from <id> --to <id>`.
4. Add its terms to `THIRD-PARTY.md`, and set `"provider": "<name>"` in `config.json`.

Read the service's terms first: whether an app like this may use it, how often, and what it must
show. Ask it gently (the `refresh` rates), and never put a key or secret in the file.
