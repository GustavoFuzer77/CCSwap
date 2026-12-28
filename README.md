# ccswap

Switch between your Claude Code accounts in the terminal and keep working on the same thing.

Full guide: [English](GUIDE.md) · [Português](GUIA.md)

> Prototype. Tested on Windows 11 with Claude Code 2.1.358. The Linux and macOS code exists but is untested.

## Quick start

Requires [Rust](https://rustup.rs) and [Claude Code](https://code.claude.com). From a clone of this repository:

```
cargo install --path .

ccswap setup           # add accounts, one slot at a time, with the official sign-in
ccswap                 # open Claude on the account with the most room
ccswap list            # accounts and usage
ccswap switch --light  # continue this folder's last conversation on another account
ccswap auto light      # switch automatically in this project
```

`claude` arguments work as usual: `ccswap --model opus`.

## How it works

1. Each account has its own folder (`CLAUDE_CONFIG_DIR`), as the Claude Code docs recommend.
2. Usage for the 5-hour and 7-day windows comes from the `statusLine`, and the end of each turn from a hook. Both are set for the session only, with `--settings`.
3. When usage passes 90% and the turn ends, ccswap closes Claude and continues on another account. The original conversation is untouched.

There are two ways to continue:

| | `light` | `on` / full |
|---|---|---|
| Carries | a summary, into a new conversation | the full conversation, with `--resume` |
| Limit used on the new account | little | more, for long conversations |
| Claude Code asks for confirmation | no | yes |

If the summary fails, the full conversation is carried instead.

Auto switch doesn't happen when the project hasn't turned it on, no other account is under the threshold, background tasks are running, or you started Claude with an option ccswap can't repeat.

## Limitations

- A draft typed right after a turn ends can be lost in the switch.
- An account's usage is unknown until its first reply through ccswap. Until then it counts as 0%.
- Inside ccswap, its `statusLine` replaces yours.
- Plugins, MCP servers and project memory don't move between accounts.

## Accounts

ccswap runs the official, unmodified `claude` and never reads, copies or sends credentials. Anthropic's [terms](https://code.claude.com/docs/en/legal-and-compliance) apply to how you use your accounts.

## License

[MIT](LICENSE)
