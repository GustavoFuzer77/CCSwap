# ccswap guide

[Português](GUIA.md)

## Concepts

- **Slot:** a name (`personal`, `work`) tied to a Claude Code account folder. The sign-in lives in that folder, kept by Claude itself.
- **Auto switch:** turned on per project, and covers its subfolders. Off by default.
- **Light switch:** carries only a summary and starts a new conversation.
- **Full switch:** carries the whole conversation.

## Install or update

From the ccswap folder:

```
cargo install --path .
```

## Add accounts

| Situation | Command |
|---|---|
| The account you already use with `claude` | `ccswap add personal --default` |
| An existing account folder | `ccswap add work --dir /full/path/to/.claude-work` |
| A new account | `ccswap add other` |
| Several, one by one | `ccswap setup` |

**You are only asked to sign in if the folder isn't signed in yet.** Otherwise `add` prints `signed in as <email>`. The same account can't fill two slots.

## Open Claude

```
ccswap                            # on the account with the most room
ccswap --account work             # on a specific account
ccswap --account work --resume    # pick an old conversation from that account
ccswap --account work --continue  # go back to its last conversation here
ccswap --model opus               # claude arguments work as usual
```

`--account` only **opens** an account you already added. If you start with `claude`, ccswap isn't involved.

## Auto switch

In the project folder:

```
ccswap auto light   # carry a summary
ccswap auto on      # carry the full conversation
ccswap auto off     # turn it off
```

Past 90%, ccswap waits for the turn to end and switches. Don't type at that moment: the draft can be lost.

## Switch by hand

Exit Claude and, in the same folder:

```
ccswap switch --light        # with a summary, to the account with the most room
ccswap switch work --light   # with a summary, to a specific account
ccswap switch                # with the full conversation
```

It continues the most recent conversation of that folder, across all accounts.

On a full switch, Claude Code says the session belongs to another account. The preselected options exit or go back; to continue, choose **Copy to … and continue**, then **Continue**.

## Usage

```
$ ccswap list
personal         5h 7% · 7d 13%
work             5h ? · 7d ?
```

- `?`: no reply on this account through ccswap yet. Counts as 0%.
- `reset`: the window has reset since the last reading.
- Numbers are from the last time ccswap used the account, not live.

Inside Claude, the status line shows the current account: `⟳ work · Opus · 5h 42% · 7d 18%`.

## All commands

| Command | What it does |
|---|---|
| `ccswap setup` | add accounts, one by one |
| `ccswap add <name>` | add an account |
| `ccswap login <name>` | sign in to a signed-out slot |
| `ccswap remove <name>` | remove a slot, keeping its folder |
| `ccswap list` | show accounts and usage |
| `ccswap auto on\|light\|off` | auto switch in this project |
| `ccswap switch [name] [--light]` | switch by hand |
| `ccswap sync <from> <to>` | copy `settings.json`, `CLAUDE.md` and `keybindings.json`, only if missing |
| `ccswap --help` | help |

## Troubleshooting

**Wrong account in a slot.** Open it with `ccswap --account <name>` and use `/login` inside Claude. On the `--default` slot this also changes the account of the `claude` command.

**It didn't switch at 90%.** Check that:

- `ccswap list`, run in the project folder, shows auto switch on;
- Claude was started with `ccswap`;
- the other account is under 90%;
- no background tasks were running;
- there was no `can't repeat … on another account` message at startup;
- you didn't pass `--settings`, which turns the integration off.

**Welcome screens or "Trust this folder?" showed up.** Normal the first time for each account, and for each folder on that account.

**My plugins or MCP servers are missing on the other account.** They belong to each account and have to be installed there.

## Settings

Stored in `~/.ccswap/config.json`. To switch earlier, change `threshold`:

```json
"threshold": 85
```
