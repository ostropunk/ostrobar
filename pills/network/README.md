# Network (`network`)

Shows whether you are connected to the internet.

A globe means that you are online. Otherwise the pill says what is wrong: that you have to log in, that the connection is limited, or that you are offline. Rest the
pointer on it to read the state in words.

It has no settings.

## What it needs

- `networkmanager`, with its connection check turned on. Without NetworkManager, the pill isn't shown

The check is made by NetworkManager. The bar itself sends nothing.
