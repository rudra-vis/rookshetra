import { Link } from 'react-router';
import { Icon } from '../look/icons';
import { Art } from '../look/Sprite';
import { AboutMe } from './AboutMe';
import './about.css';

/** Who made the app, what it is made of and under which licences, with links to the source of each part. */
export function About() {
  return (
    <div className="page about-page">
      <div className="topline">
        <div className="l">
          <h1>About Rookshetra</h1>
        </div>
      </div>
      <div className="agrid">
        <div className="acol">
          <section className="ahero" aria-label="What Rookshetra is">
            <div className="in">
              <p className="abig">
                Rookshetra turns your own games into training. It works offline: your games stay on this computer, and the chess engine
                runs here too.
              </p>
              <Link className="anum" to="/about/numbers">
                <b id="anum-name">How the numbers work</b>
                <span id="anum-line">Where every score, count and verdict comes from, how it was checked and where it falls short.</span>
                <Icon name="right" />
              </Link>
            </div>
            <Art piece="wn" />
          </section>
          <AboutMe />
        </div>
        <section className="block alic" aria-label="Licences">
          <h2>Licences</h2>
          <ul>
            <li>
              <strong>Rookshetra</strong> is free software under the GNU General Public License, version 3 or later. You may use,
              study, change and share it. Source code:{' '}
              <a href="https://github.com/rudra-vis/rookshetra">github.com/rudra-vis/rookshetra</a>.
            </li>
            <li>
              <strong>Stockfish</strong> (the chess engine) is free software under the GNU General Public License, version 3. It is
              included as a separate program, unchanged. Its licence is the file COPYING that comes with the installer, and also at{' '}
              <a href="https://github.com/official-stockfish/Stockfish/blob/sf_19/Copying.txt">Copying.txt</a>. Its source code:{' '}
              <a href="https://github.com/official-stockfish/Stockfish/tree/sf_19">github.com/official-stockfish/Stockfish</a>.
            </li>
            <li>
              <strong>The practice puzzles</strong> (under Puzzles, in Train this theme) come from the Lichess puzzle database,{' '}
              <a href="https://database.lichess.org/#puzzles">database.lichess.org</a>. The database is in the public domain
              (CC0): you may use it for anything. Thank you, Lichess.
            </li>
            <li>
              <strong>What the two bots on Play know of other players</strong> was counted from rated games of November 2026 on the{' '}
              <a href="https://database.lichess.org/">Lichess open database</a>, released under CC0, in six rating bands. The small
              files hold numbers only: no names, ratings or game ids. Thank you, Lichess.
            </li>
            <li>
              <strong>How common each opening is and what players answer</strong> (under Openings, and in its lessons) was counted from
              rated games of November 2026 in Lichess’s <a href="https://database.lichess.org/#standard_games">open game database</a>,
              released under CC0. The file holds counts only: no names, ratings or game ids. The best move against each answer is
              Stockfish’s. Thank you, Lichess.
            </li>
            <li>
              <strong>The line on the idea of an opening</strong> is our short version of its page in{' '}
              <a href="https://en.wikibooks.org/wiki/Chess_Opening_Theory">Chess Opening Theory</a>, a book on Wikibooks by its
              contributors, under the licence <a href="https://creativecommons.org/licenses/by-sa/4.0/">CC BY-SA 4.0</a>. These lines
              are under the same licence, and each links to the page it comes from.
            </li>
            <li>
              <strong>Archivo</strong> (the typeface) is under the SIL Open Font Licence 1.1. Its licence is the file archivo-OFL.txt that
              comes with the app.
            </li>
            <li>
              <strong>cm-chessboard</strong> (the board) is under the MIT licence.
            </li>
            <li>
              <strong>The pieces on the board</strong> are pictures by Cburnett and Rfc1394 from{' '}
              <a href="https://commons.wikimedia.org/wiki/Category:SVG_chess_pieces/Standard">Wikimedia Commons</a>, adapted for
              cm-chessboard, under the licence <a href="https://creativecommons.org/licenses/by-sa/3.0/">CC BY-SA 3.0</a>. Here the
              black ones have a thin light edge; the changed pictures are under the same licence.
            </li>
            <li>
              The Rust libraries and the web libraries inside the app, with their licences, are listed in the file THIRD_PARTY.md of
              the source code.
            </li>
          </ul>
        </section>
      </div>
      <p className="afoot">
        There is no warranty, to the extent the law allows. Rookshetra is not connected to Lichess, Chess.com or the Stockfish team.
      </p>
    </div>
  );
}
