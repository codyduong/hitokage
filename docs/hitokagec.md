# hitokagec

*hitokage* ships with *hitokagec*, a command line interface for controlling a running bar. It
talks to *hitokage* over a local socket (a named pipe on Windows) that is independent of your
tiling manager, so it works the same whether or not you use komorebi.

```sh
hitokagec start            # launch a detached hitokage instance
hitokagec reload           # reload init.lua and styles.css immediately
hitokagec status           # print runtime status (pid, config dir, komorebi, ...)
hitokagec watch off        # turn filesystem hot-reload off at runtime (on|off)
hitokagec log              # stream the bar's log (Ctrl-C to stop)
hitokagec restart          # stop the running instance and start a fresh one
hitokagec stop             # gracefully shut the running instance down
hitokagec config path      # print the resolved configuration directory
```

## Commands

| Command | Description |
| --- | --- |
| `start [--no-watch]` | Launch a new *hitokage* instance, detached from the terminal. `--no-watch` starts it with hot-reload watching off. Reports an error if the instance exits within a second, e.g. on a broken `init.lua`. |
| `stop` | Gracefully shut the running instance down. |
| `reload` | Reload `init.lua` and `styles.css` immediately. |
| `restart [--no-watch]` | Stop the running instance, if any, and start a fresh one. |
| `status` | Print the running instance's pid, configuration directory, komorebi connection, watch state and bar count. |
| `watch <on\|off>` | Turn filesystem hot-reload watching on or off at runtime. |
| `log [--once]` | Stream the running instance's log, following live by default. `--once` prints the buffered log and exits. The log is kept in memory, so it is lost when the bar exits. |
| `config path` | Print the resolved configuration directory. |
| `ping` | Check that an instance is running and answering. |
| `completions <shell>` | Print a completion script for `bash`, `elvish`, `fish`, `powershell` or `zsh`. |

## Options

| Option | Description |
| --- | --- |
| `--config-dir <DIR>` | Use `DIR` as the configuration directory. Sets `HITOKAGE_CONFIG_HOME` for this command and any instance it starts. |
| `-v`, `--verbose` | Print what *hitokagec* is doing. With `start`, the new instance stays attached to the terminal so its startup logs are visible. |

Run `hitokagec --help` or `hitokagec <command> --help` for details.
