<p align="center"><img src="docs/pictures/logo.svg" width="96" alt=""></p>

<h1 align="center">Rookshetra</h1>

<p align="center"><b>Get better at chess with your own games, and play bots made from the opponents you really meet.</b><br>
A free desktop app for Linux and Windows. It works offline, without an account.</p>

<p align="center">
<a href="https://github.com/rudra-vis/rookshetra/releases/latest">Download</a> ·
<a href="https://rudra-vis.github.io/rookshetra/for-new-people/guide/">User guide</a> ·
<a href="https://rudra-vis.github.io/rookshetra/for-new-people/engineering/">Engineering drawings</a>
</p>

![A blunder in a real game: the card says why the move was bad and what was better, and an arrow shows it on the board](docs/pictures/review.png)

## What it does

**It explains your games.** Rookshetra fetches the games you played on Lichess and Chess.com and lets Stockfish look at every move. A weak move gets a reason in plain words, the better move, and an arrow on the board.

**It makes puzzles of your mistakes.** They come back when you are about to forget them.

**It plays like the people you meet.** Easy, Mid and Best are made from the opponents in your last 100 games. They make the mistakes people make, at the moments people make them. Stockfish judges the moves, and a formula you can read picks one: [how the engine works](https://rudra-vis.github.io/rookshetra/how-the-engine-works.html).

![Pick your opponent: Easy, Mid and Best play like your weaker, middle and stronger opponents, and Stockfish at a rating you pick](docs/pictures/play.png)

**It shows what to work on:** whether you are getting better, which kind of mistake costs you most, and which opening needs work.

![Progress: the accuracy of the last 100 games, the costliest kinds of mistake, and the opening that needs work](docs/pictures/progress.png)

There is more: 149 openings with a lesson for each, your own endgames to play again, and a search that understands "lost black sicilian last month". The [user guide](https://rudra-vis.github.io/rookshetra/for-new-people/guide/) shows every part. For each one it says how well it works, with the numbers, and what it can't do.

## Install

Download the file for your system from the [Releases page](https://github.com/rudra-vis/rookshetra/releases/latest).

| System | File | How |
| --- | --- | --- |
| Ubuntu 24.04, Mint 22, Debian 13, or newer | `Rookshetra_…_amd64.deb` | `sudo apt install ./Rookshetra_*.deb` |
| Other Linux from 2024 or newer | `Rookshetra_…_amd64.AppImage` | `chmod +x Rookshetra_*.AppImage`, then start it |
| Windows | `Rookshetra_…_x64_en-US.msi` | double-click it |

Windows says "Windows protected your PC", because the app has no paid certificate. Press **More info**, then **Run anyway**.

When it starts, type your Lichess or Chess.com name and your email address, and press **Save and import my games**. The two sites want to know who is asking; the address goes only to them. The rest happens on its own: your newest 100 games are analysed one after another, and you can look at each one as soon as it is done.

### What leaves your computer

Your games, results and settings stay in a folder on your computer. The app goes online only when you ask it to:

| When you | it contacts |
| --- | --- |
| fetch games | Lichess and Chess.com, with your name there and your email address |
| download the endgame tables | the tablebase server of Lichess |
| check for updates | the Releases page of this repository |

## Build it yourself

You need [Rust](https://rustup.rs) 1.91.1 or newer, Node 24 and [pnpm](https://pnpm.io/installation). On Linux also the libraries that Tauri uses:

```
sudo apt install build-essential curl libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev libjavascriptcoregtk-4.1-dev librsvg2-dev
```

Then:

```
git clone https://github.com/rudra-vis/rookshetra
cd rookshetra
make stockfish      # downloads Stockfish 19 (81 MB) and checks its checksum
make dev-desktop    # builds the app and opens it
```

`make check` runs the format, the lint and all tests. It also needs [cargo-deny](https://github.com/EmbarkStudios/cargo-deny) and [gitleaks](https://github.com/gitleaks/gitleaks), and Rust 1.91.1 exactly: a newer one has new lint rules. How to make an installer is in [docs/release.md](docs/release.md).

## How it is made

A core in Rust holds every chess rule and every decision. It never touches a file, the network or the clock, so all of it can be tested. Tauri opens the window, React draws the screens, SQLite keeps the games, and Stockfish runs beside it as a program of its own.

- [ARCHITECTURE.md](docs/ARCHITECTURE.md): the parts, the rules between them, and where to start
- [Engineering drawings](https://rudra-vis.github.io/rookshetra/for-new-people/engineering/): the same on 26 sheets, down to the tables of the database
- [Chess correctness report](docs/evidence/oracle-report.md): the app's numbers against sources nobody here wrote
- [Grades](docs/grades.md), [explanations](docs/explain.md), [bots](docs/levels.md), [openings](docs/openings.md), [endgames](docs/endgames.md), [search](docs/search.md), [square control](docs/square-control.md): the exact rules

The guide and the drawings are also in the repository, in [docs/for-new-people](docs/for-new-people): open their `index.html` and they work without the network.

### How it was built

I built this with Claude, Anthropic's AI. I decide what the app does, how the bots should play and what is good enough, and I test it by playing. Claude writes most of the code, the tests and the drawings. Every step ends with the tests, and with a look at the real window.

The work happens in a private repository, and each release arrives here as one commit. Comments in the code name its steps and bugs ("Step 10br", "B-124") and now and then a file that is not here.

### Found a bug?

[Open an issue](https://github.com/rudra-vis/rookshetra/issues), with what you did, what you saw and what you expected. A pull request is welcome too: I bring the change in by hand, with your name in the commit.

## About me

I'm Rudranil Bhowmik. I made Rookshetra: it finds the mistakes in your games, turns them into training, and builds bots that play like the people you meet. All of it runs on your own computer.

Rookshetra is free. To support it, star it on GitHub, tell a friend, or hire me.

AI, apps, DevOps, crypto, encryption, privacy tools: bring me the hard one. Anything but hacking. **If it runs on a computer, I'll take it on.**

[Website](https://rudranilbhowmik.dev/) · [GitHub](https://github.com/rudra-vis) · [LinkedIn](https://www.linkedin.com/in/rudranil-bhowmik-a23057433/) · [X](https://x.com/4rkh4ng31) · [contact@rudranilbhowmik.dev](mailto:contact@rudranilbhowmik.dev)

## Licence

Rookshetra is free software under the GNU General Public License, version 3 or later ([LICENSE](LICENSE)). Stockfish is included as a separate program under the same licence ([its source](https://github.com/official-stockfish/Stockfish/tree/sf_19)). The chess pieces (CC BY-SA 3.0, by Cburnett and Rfc1394, from Wikimedia Commons) and the lines on the idea of an opening (CC BY-SA 4.0, from the Wikibooks book [Chess Opening Theory](https://en.wikibooks.org/wiki/Chess_Opening_Theory)) keep their own licences. Everything inside, with its licence: [THIRD_PARTY.md](THIRD_PARTY.md).

The practice puzzles, how common each opening is, what players answer to it, and what the Natural bot knows of other players all come from the [Lichess open database](https://database.lichess.org/), which Lichess gives to everyone under [CC0](https://creativecommons.org/publicdomain/zero/1.0/). Thank you, Lichess.

Rookshetra is not connected to Lichess, Chess.com or the Stockfish team.
