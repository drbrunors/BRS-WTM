# GUI, CLI and service usage

## GUI

Start **BRS WTM** from the Start Menu. Right-click a process for actions.
The badge in the top-left corner of the status bar shows whether the GUI is
connected to the service; run it as administrator to send commands through the
service.

## CLI

```text
brs list --sort mem -n 20          one-shot listing
brs list --json                    the same as JSON (also `info`, `ports`)
brs sensors --json                local read-only hardware readings
brs cores                         logical processors and relative P/E tiers
brs affinity 1234 --ecores         use the regular efficient tier
brs power show                    shared Windows frequency policy (read-only)
brs top                            live view (c/m/d/p/n to sort, q to quit)
brs info chrome                    details of every chrome.exe
brs kill 1234 --tree               end a process and its descendants
brs suspend notepad / brs resume notepad
brs trim chrome                    trim the working sets of chrome.exe processes
brs dump 1234                      full memory dump file, for debugging
brs priority 1234 below-normal
brs affinity 1234 0-3,6
brs eco 1234 on
brs limit 1234 --cpu 10 --memory 2G   hard caps (Ctrl+C lifts them)
brs history --hours 24             long-term per-app usage and findings
brs app-limit set node.exe --cores 2 --memory 8G   persistent app budget
brs app-limit list                 configured app limits and their usage
brs ports --known                  listening ports of dev tools and servers
brs free-port 3000 --yes           end whatever keeps port 3000 busy
brs config show                    the service's configuration
brs config check my.toml           validate a file
brs config apply my.toml           validate and apply it (elevated)
brs tools status                   hostname, Windows build, uptime, activation
brs tools inventory --json         hardware, disks, network and installed software
brs tools clean                    scan temporary files; add --apply to clean
brs tools sfc --yes                run sfc /scannow
```

Targets are PIDs or image names (`.exe` optional, case-insensitive).
Store support actions are also listed under `brs tools`. Mutating actions
require an elevated prompt, confirmation (`--yes` on the CLI) and are logged
in `%ProgramData%\BRSWTM\logs\system-tools.log`.

## Service

```text
brswtm-service install | uninstall | start | stop
brswtm-service cleanup             remove BRS WTM's program blocks and firewall rules
brswtm-service console --data-dir .\data    run the engine in the foreground
```

The service runs as SYSTEM, so `install` refuses a folder that others than
administrators can change (or that a folder above lets them move): install
from Program Files with the [MSI or reviewed install script](installation.md). To install a development
build from its build folder, set `BRSWTM_ALLOW_ANY_INSTALL_DIR=1` first, on
a development machine only.
