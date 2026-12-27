# Habit data (Step 10ay)

Six files, one per rating band: what players of that band usually play, counted from Lichess, and the weights
that turn it into one number per legal move, the habit score. Compiled into `coach-core` (`human2/habits.rs`);
nothing is read from a disk at run time. Committed once, never changed: a different file is a different engine.

**Source:** rated standard games of November 2026 from <https://database.lichess.org> (CC0, public domain).
Both players within 50 points of the band, no BOT accounts, 3 minutes or more each. No names, ratings or game
ids are in the files. Thank you, Lichess.

| file | games | positions | bytes | sha256 (first 16) |
| --- | --- | --- | --- | --- |
| habits-600-700.bin | 19,771 | 992,815 | 2,127,403 | 1677309a426f4aac |
| habits-900-1000.bin | 109,541 | 6,262,051 | 6,401,306 | bb823d666bdb7931 |
| habits-1300-1400.bin | 157,518 | 10,037,338 | 7,949,823 | d1947486a3f1c63b |
| habits-1650-1750.bin | 163,675 | 11,404,834 | 8,479,510 | 2bec15c8c7c9b02e |
| habits-2000-2100.bin | 113,318 | 8,437,864 | 7,531,132 | de7790b65c00b60e |
| habits-2350-2450.bin | 20,068 | 1,609,222 | 3,252,102 | ef5da2ac043c45cd |

`golden-habits.tsv`: 90 Lichess positions and 38 made-up ones (first moves, castling, en passant, promotion,
check) with the habit score of every legal move, 4,167 moves. The test `s10ay_5_*` holds the Rust code to it
within 1e-4.

## Format (little endian)

| part | what |
| --- | --- |
| 8 bytes | `HABITS1\n` |
| u32, u64 | games, positions counted |
| u32 + text | length of the band's name, the name |
| u32 + f64 each | 2,665 weights |
| 73,728 x f32 | `rsq[part of the game x 24576 + move]` |
| 4 tables | reply, follow-up, exact reply, exact follow-up |

A table is a u32 number of rows, then three whole columns of LEB128 numbers: the keys (each as the difference
from the row before), how often it was played, how often it was possible. `move = piece x 4096 + from x 64 + to`
seen from the mover's side. A row that is not there says nothing.

## Finishing (`finish.tsv`)

What players of each band look at once they are 5 or more points of material ahead: 44 facts for each of three
amounts of pieces the other side has left (none, up to 5 points, more), one column of weights per band. One pick +
habits adds the sum to a move's habit score on those turns only (`human2/habits/finish.rs`); on every other turn the
score is the habit score, bit for bit. Fitted on games that are in no count above, 2,735 to 47,479 far-ahead turns a
band (600-700, with 14,121: started from 62,206 turns that are partly in the counts). Same source and licence.

`golden-finish.tsv`: 108 far-ahead Lichess positions with what the study's code adds to every legal move, 3,534 moves.
The test `finish_every_golden_position_adds_what_the_study_adds` holds the Rust code to it within 1e-4.
