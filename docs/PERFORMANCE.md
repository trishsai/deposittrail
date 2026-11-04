# Performance

Measured on 2026-12-26 with the release build of the desktop app.

| | |
|---|---|
| Machine | MacBook Air (M2, 8 cores, 16 GB), macOS 15.6.1, built-in display at 60 Hz |
| Load average while measuring | 2.0 to 4.8, noted beside each figure below. Above 8 counts as a busy Mac and was not used. |

## How to measure again

```sh
python3 scripts/perf/run.py build
python3 scripts/perf/run.py measure --work <a folder with 3 GB free>
```

The build has the `perf` feature, which no released build has. It lets
[a script](../scripts/perf/probe.js) inside the window press the buttons and time the result, and
it has its own app identifier, so an installed copy and its settings are left alone. The window
must stay visible: a hidden window is not drawn. Results are written to `results.json`.

## Start and memory

The sample business (about 1,400 bank rows).

| Measure | Result | Load |
|---|---|---|
| Start to the first screen with figures, five runs | median 1,114 ms, worst 2,325 ms (665 to 2,325) | 4.2 to 4.4 |
| Memory, idle for 60 seconds | 240 MB resident, 184 MB footprint, across four processes | 3.4 |

The worst run was the first after building. No run followed a restart of the Mac, so the system's
file cache was warm in all of them.

The idle figure is for the home screen of a freshly opened app. In the ordinary build, just after
loading the sample and opening all ten sections in both themes, the footprint was 388 MB: 99 MB
for the app and the rest for the web view. After quitting and opening it again it was 266 MB. Left
alone for 30 seconds, the app and its web view used less than a tenth of a second of processor time.

The app's memory is its own process and the three WebKit processes the system starts for it.
They are told apart by being new, so another app opening a web view meanwhile is counted too.
One run that reported seven processes and 520 MB was set aside for that reason.

## Importing 200,000 bank rows

A 7.9 MB CSV, imported through the same operation a dropped file uses. Load 3.2.

| Measure | Result |
|---|---|
| Time | 27 seconds |
| Peak memory (resident, all processes) | 268 MB |
| Memory a minute afterwards | 268 MB resident, 160 MB footprint |
| Frames while importing | median 17 ms, 95th percentile 18 ms, worst 27 ms |
| Slowest answer to another request meanwhile | 4 ms |

Rows are saved in transactions that grow from 1,000 to 10,000. With 1,000 throughout, the same
import took 79 seconds. A file of 150,000 rows then wrote 8 GB to the disk; it now writes 1.6 GB.

## Larger histories

Synthetic histories made by `dt-cli bench-synthetic`, spread over two years. Times are from the
press until the screen has its figures and has drawn twice.

| | 10,000 rows | 100,000 rows | 500,000 rows |
|---|---|---|---|
| Load average | 3.6 | 2.9 | 2.9 |
| Start to the home screen (inside the window) | 0.26 s | 0.87 s | 4.1 s |
| Opening a section, typical | 50 to 75 ms | 50 to 165 ms | 45 to 80 ms |
| Fee X-ray, first opening | 56 ms | 164 ms | 1.2 s |
| Search | 2 to 4 ms | 3 to 14 ms | 3 to 5 ms |
| Opening All transactions | 55 ms | 46 ms | 183 ms |
| Each further page of it | 15 to 32 ms | 20 to 36 ms | 51 to 66 ms |

A section that was already loaded ahead opens without waiting for the engine, which is why some
times do not grow with the history. For scale, the sample business writes about 1,400 bank rows a
year.

## Frames

Intervals between frames while something moves, over every history size. 17 ms is one frame at
60 Hz.

| Movement | Median | 95th percentile | Worst |
|---|---|---|---|
| Changing section | 17 ms | 17 to 38 ms | 82 ms (the home screen) |
| Opening the money trail | 17 ms | 24 to 25 ms | 76 ms |
| Closing a sheet | 17 ms | 18 to 41 ms | 50 ms |
| Scrolling the ledger | 17 ms | 18 to 19 ms | 32 ms |
| Changing theme | 17 ms | 18 to 37 ms | 63 ms |

## On Windows

Taken by the [installer workflow](PACKAGING.md) from the installed app on GitHub's Windows Server
2025 machine, which has no graphics card. A real computer should be faster; none was tried.

| Measure | Result |
|---|---|
| Start to the window | 0.1 s |
| Loading the sample business (48 files) | 12 to 19 s over five runs |
| Memory at the welcome screen | 353 MB resident: 35 MB for the app, 318 MB for WebView2 |
| Memory with the sample open | 638 MB resident: 126 MB for the app, 512 MB for WebView2 |
| Frames while opening sections and changing theme | median 15.6 ms, 95th percentile 15.7 ms, over 2,759 frames |

## Known to be slow

The home screen's figures are worked out from the bank rows each time they are asked for. The
operation behind them takes about 55 ms at 10,000 rows, 660 ms at 100,000 and 3.6 s at 500,000,
and nearly all of it is two queries that read every row: spending by category and the state of
each deposit. It is left as it is. Memory-mapping the database cut about 30% off the 500,000-row
figure in a trial, but a memory-mapped file on a drive that fails or is pulled out ends the app
instead of returning an error. The synthetic rows are also in random date order, which reads from
disk worse than files imported in date order.

## Not measured

- Windows on a real computer, and large histories on Windows.
- Start after a restart of the Mac, and a 120 Hz display.
- Memory with a local model loaded.
- A 200 MB file in the desktop app. The interface tests import one in a browser and check only
  that it works.
- Energy use.
