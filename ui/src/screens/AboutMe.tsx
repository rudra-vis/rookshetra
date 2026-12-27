import { Art } from '../look/Sprite';
import './aboutme.css';

/** Where to find the maker. The desktop shell opens exactly these (coach-api, `is_site_link`): change both together. */
const WAYS: [string, string][] = [
  ['Website', 'https://rudranilbhowmik.dev/'],
  ['GitHub', 'https://github.com/rudra-vis'],
  ['LinkedIn', 'https://www.linkedin.com/in/rudranil-bhowmik-a23057433/'],
  ['X', 'https://x.com/4rkh4ng31'],
  ['contact@rudranilbhowmik.dev', 'mailto:contact@rudranilbhowmik.dev'],
];

/** The card on who made the app and how to support it, the same as on the website: in Settings and on About (Step 10bu). */
export function AboutMe() {
  return (
    <section className="ame" aria-label="About me">
      <div className="amein">
        <h2>About me</h2>
        <p>
          I’m Rudranil Bhowmik. I made Rookshetra: it finds the mistakes in your games, turns them into training, and builds bots that
          play like the people you meet. All of it runs on your own computer.
        </p>
        <p>Rookshetra is free. To support it, star it on GitHub, tell a friend, or hire me.</p>
        <p>
          AI, apps, DevOps, crypto, encryption, privacy tools: bring me the hard one. Anything but hacking. <strong>If it runs on a computer, I’ll take it on.</strong>
        </p>
        <div className="ways">
          {WAYS.map(([name, url]) => (
            <a key={url} href={url}>
              {name}
            </a>
          ))}
        </div>
      </div>
      <Art piece="wk" />
    </section>
  );
}
