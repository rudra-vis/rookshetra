// The core's modules by what they are for. build.mjs stops when a module is missing here or no longer exists.
export const areas = [
  {
    name: 'Chess and numbers', says: 'Boards, moves, game files, material, the chance to win.',
    modules: { model: 'the shared types: game, move, score, puzzle', pgn: 'game text to moves, clocks and positions', details: 'how a game ended, its speed, its opening', uci: 'the engine’s lines of text to scores', history: 'when a search must know the moves before', material: 'piece values, trades on a square', winchance: 'a score as a chance from 0 to 100', config: 'settings and their limits', error: 'one error type for each port', dates: 'one way to write a date' },
  },
  {
    name: 'Judging', says: 'What each move was worth.',
    modules: { queue: 'which game comes next, pause, time left', analysis: 'one game: two lines for each position', labels: 'inaccuracy, mistake or blunder', grades: 'one of ten grades, and accuracy', movefacts: 'the kind of a move and why it was weak', themes: 'fork, pin, free piece, back rank, mate', control: 'who holds each square', cards: 'the numbers on a game’s card', compare: 'our labels beside Lichess’s', report: 'the worst moves, for the command line' },
  },
  {
    name: 'Explaining', says: 'Why, in plain words.',
    modules: { explain: 'collects the facts of one card', because: 'why a weak move is weak, first rule that fits', why: 'why the better move is better, at most two', bait: 'a capture that looks free and is not', plain: 'every sentence the app can write', move_says: 'what a move does, in a few words', route: 'where the better move leads', show: 'a sentence as a position with arrows', goal: 'what a puzzle asks for' },
  },
  {
    name: 'Training', says: 'Puzzles, their looks and when they come back.',
    modules: { puzzles: 'makes puzzles and judges answers', variants: 'mirrored and colour-swapped looks', review: 'SM-2: when a puzzle comes back', outside: 'the Lichess practice puzzles and their bands', today: 'the day’s five and the game to look at', endgames: 'own endgames to play out', endgame_plan: 'what a drill says: the plan, the slip' },
  },
  {
    name: 'Openings', says: 'Names, book lines, lessons and drills.',
    modules: { openings: 'the name and code of an opening', book: 'book lines, and the bot’s book replies', book_eval: 'the engine’s word on every book line', tree: 'the player’s games as one tree', opening_drills: 'lines where the player slips', opening_pages: 'what an opening’s page shows', opening_ideas: 'one line on the idea', openings_played: 'what people really answer', openings_count: 'the tool that counted it', learn: 'a lesson: watch, play, repeat' },
  },
  {
    name: 'Playing', says: 'The live game, the clock and the bots.',
    modules: { play: 'the live game, its end, its PGN', clock: 'the chess clock', assist: 'which helpers a game allows', stuck: 'check, and why a piece cannot move', levels: 'the list of opponents and who answers', human2: 'the bots: tags, weights, draw, think', human: 'the earlier bot, and thinking time', movemap: 'every legal move, graded' },
  },
  {
    name: 'Finding', says: 'Search, weak spots and progress.',
    modules: { search: 'words to a game filter', moments: 'words to moves in games', profile: 'where the points go', progress: 'two piles of games compared', progress_chart: 'one point for each game' },
  },
  { name: 'Fetching', says: 'New games from the sites, and opened files.', modules: { sync: 'one site: ask, save, move the mark', study: 'any PGN file, kept apart' } },
  { name: 'Edges', says: 'The five ports, their fakes and the shared tests.', modules: { ports: 'what the core asks of the outside', fakes: 'answers from memory, for tests', testing: 'one test suite for each port, and the oracle' } },
];
