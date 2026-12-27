/**
 * The two bots the Play menu offers for Easy, Mid and Best (Steps 10ay, 10bp). The ids are the backend's, the first is the one
 * marked until the other is chosen. They are one bot until a side is far ahead, where Natural also knows how to finish. What
 * `about` says of each is measured: docs/how-the-engine-works.html.
 * `suits` is the author's advice, not a measurement; nothing is chosen for the player by rating.
 */
export const HUMAN_ENGINES = [
  { id: 'one-pick-habits', label: 'Natural', about: 'Closer to a real person. Common openings, and it wins more of the games it should.', suits: 'Best if you are rated 800 or more', lichess: true },
  { id: 'one-pick-habits-plain', label: 'Unpredictable', about: 'Plays like Natural, but often lets a won game slip away.', suits: 'Best if you are rated under 800', lichess: true },
] as const;
