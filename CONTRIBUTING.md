# Contributing

Thank you for wanting to help! ostrobar is mainly made for one person's desktop, so not every idea will fit. Please ask in an issue before you
start on something large.

## Report a fault

Open an issue, and say:

- what you did, what happened, and what you expected
- what `ostrobar report` prints: versions, which pills you use, and warnings from the log

**Read the report before you post it.** The log can name your files and apps.

If the fault is a security hole, don't describe it in an issue. Open one that only says that you have found something, and you will be told where to
send it.

## Translate

You need no code for this. See [Languages](languages/README.md).

## Make a pill

A pill of your own doesn't have to be part of ostrobar. Anyone can put it in their own folder of pills. [How to make one](docs/developing.md#make-a-pill).

## Change the code

1. Read [Developing ostrobar](docs/developing.md), above all [the rules](docs/developing.md#the-rules).
2. Make your change on a branch. Keep it to one thing.
3. Add a test that fails without your change, if it can be tested.
4. Change the documentation too. If users will notice the change, add a line under "Unreleased" in `CHANGELOG.md`.
5. Run [the checks](docs/developing.md#before-you-commit). GitHub runs them too.
6. If the change can be seen, [try it next to your own bar](docs/developing.md#run-it-from-the-source). You don't need a virtual machine for that.
7. Open a pull request. Say what it changes and why, and what you have tested. Add a picture if the change can be seen, with made-up data in it.

Your contribution gets the same [MIT licence](LICENSE) as the rest.

## With a coding agent

That is fine. Much of ostrobar is written that way.

- [AGENTS.md](AGENTS.md) tells the agent what it needs to know. Most agents read it by themselves.
- **You are responsible for the change.** Read it, try it, and be able to explain it.
- Say in the pull request that you used an agent.
- Let it work in a copy of the source, and run the tests in `tests/vm` only in a virtual machine.
