import { createFileRoute, Link } from '@tanstack/react-router';
import type { ReactNode } from 'react';
import { AppWindow } from '@/components/app-window';
import { Icon } from '@/components/icon';
import { InstallCommand } from '@/components/install-command';
import { Lockup } from '@/components/logo';
import { Provider } from '@/components/provider';
import { appName, repoUrl } from '@/lib/shared';
import landingCss from '@/styles/landing.css?url';

export const Route = createFileRoute('/')({
  head: () => ({ links: [{ rel: 'stylesheet', href: landingCss }] }),
  component: Home,
});

function Doc({ to, children }: { to: string; children: ReactNode }) {
  return (
    <Link to="/docs/$" params={{ _splat: to }}>
      {children}
    </Link>
  );
}

function Home() {
  return (
    <div className="landing">
      <header className="site-head wrap">
        <Link to="/" aria-label={`${appName} home`}>
          <Lockup />
        </Link>
        <nav aria-label="Main">
          <Doc to="">Docs</Doc>
          <a href={`${repoUrl}/releases`}>Releases</a>
          <a href={repoUrl}>GitHub</a>
        </nav>
      </header>

      <main>
        <section className="hero wrap">
          <h1>
            Every AWS role you have, <br />
            one click from <br />
            your terminal.
          </h1>
          <div className="hero-side">
            <p>
              Paguri is a native desktop app that logs in to AWS and hands temporary keys to the
              tools you already use: the AWS CLI, Terraform, sops, kustomize. If you know Leapp, you
              know Paguri.
            </p>
            <InstallCommand />
            <p className="fine">
              Alpha for macOS, Windows and Linux. Free and open source, Apache-2.0.{' '}
              <Doc to="install">Windows and install notes</Doc>
            </p>
          </div>
        </section>

        <div className="stage">
          <div className="wrap">
            <AppWindow />
            <p className="fine center">
              An illustration with sample data. Start the second session and watch the terminal.
            </p>
          </div>
        </div>

        <section className="wrap" aria-label="How it works">
          <Step
            part="bow"
            title="Log in the way your company does"
            figure={<WaysFigure />}
            more={<Doc to="log-in/single-sign-on">Ways to log in</Doc>}
          >
            <p>
              Single Sign-On, a SAML page such as Google Workspace, a role in another account, or
              plain access keys. They all end up in one list.
            </p>
            <p>
              You type your company password in a browser, never into Paguri. While that login is
              valid, nothing asks you again.
            </p>
          </Step>
          <Step
            part="tooth"
            title="Change the role, not your scripts"
            figure={<SwapFigure />}
            more={<Doc to="use/named-profiles">Named profiles</Doc>}
          >
            <p>
              A session has a named profile, and several sessions can share one. Start the admin
              role, and the read-only one stops. The name now leads to the new keys.
            </p>
            <p>
              So nothing has to change in your scripts, your kustomize build, or a file that sops
              encrypted under that name.
            </p>
          </Step>
          <Step
            part="end"
            title="Keys that stay fresh, then go away"
            figure={<DayFigure />}
            more={<Doc to="use/tray">Tray and notifications</Doc>}
          >
            <p>
              Close the window and Paguri works on in the tray. It renews keys before they end, and
              right after your laptop wakes up.
            </p>
            <p>Stop a session, or quit, and its keys leave your computer’s AWS files.</p>
          </Step>
        </section>

        <section className="rules">
          <div className="wrap rules-grid">
            <div>
              <h2>You can check what it does</h2>
              <p>
                Paguri talks to AWS, to the page where you log in, and to GitHub to look for a new
                version. You can turn the last one off. There is no telemetry and no account.
              </p>
              <p>
                It uses its own name everywhere: whoever runs your cloud can find{' '}
                <code>app/Paguri</code> in CloudTrail.
              </p>
              <p className="more">
                <Doc to="reference/security">Security, for the people who decide</Doc>
              </p>
            </div>
            <KeptFigure />
          </div>
        </section>

        <section className="tools wrap">
          <h2>The rest is where you expect it</h2>
          <ul>
            {tools.map((t) => (
              <li key={t.name}>
                <Doc to={t.to}>{t.name}</Doc>
                <p>{t.text}</p>
              </li>
            ))}
          </ul>
        </section>

        <section className="get">
          <div className="wrap get-grid">
            <div>
              <h2>Try it with a role that can’t break anything</h2>
              <p>
                Paguri is an alpha: expect bugs, and changes between versions. The project has
                reviewed its own code; nobody outside has yet.
              </p>
              <p>
                Is it for work? Ask the people who run your cloud first, and send them the{' '}
                <Doc to="reference/security">security page</Doc>.
              </p>
            </div>
            <div>
              <InstallCommand />
              <p>
                <b>macOS</b> on Apple silicon or Intel, and <b>Linux</b> x86_64 with glibc 2.39 or
                newer: Ubuntu 24.04, Fedora 40 and later. Linux also needs a keychain such as GNOME
                Keyring or KWallet.
              </p>
              <p>
                <b>Windows</b> 10 or later: take the setup file from the{' '}
                <a href={`${repoUrl}/releases`}>releases</a>. SmartScreen warns about it, because it
                is not signed yet.
              </p>
            </div>
          </div>
        </section>
      </main>

      <footer className="site-foot wrap">
        <Lockup />
        <nav aria-label="Footer">
          <Doc to="">Docs</Doc>
          <Doc to="reference/security">Security</Doc>
          <a href={`${repoUrl}/blob/main/CHANGELOG.md`}>Changelog</a>
          <a href={`${repoUrl}/issues`}>Issues</a>
          <a href={`${repoUrl}/blob/main/LICENSE`}>License</a>
        </nav>
        <p>
          Built in Rust with GPUI, beside <a href="https://github.com/shoaldev/coris">Coris</a>.
          Icons are Codicons by Microsoft, CC BY 4.0. AWS is a trademark of Amazon.com, Inc. or its
          affiliates. Paguri is not affiliated with Amazon or with Leapp.
        </p>
      </footer>
    </div>
  );
}

const tools = [
  {
    to: 'coming-from-leapp',
    name: 'Coming from Leapp',
    text: 'Same layout, names and order of fields. Follow the guide your team wrote for it.',
  },
  {
    to: 'use/web-console',
    name: 'Web console',
    text: 'Open AWS in the browser as the role of a session, without another login.',
  },
  {
    to: 'use/tray',
    name: 'Tray',
    text: 'Start and stop sessions while the window is closed. The icon says if one is running.',
  },
  {
    to: 'use/tools',
    name: 'sops, kustomize, Terraform',
    text: 'Anything that reads AWS_PROFILE works, inside a container too.',
  },
  {
    to: 'reference/keys',
    name: 'No keys on disk',
    text: 'Switch to credential_process, and your tools ask Paguri each time instead.',
  },
  {
    to: 'use/filters',
    name: 'Filters and segments',
    text: 'Hundreds of roles? Narrow the list, and save the view you need.',
  },
  {
    to: 'use/web-console',
    name: 'Copy',
    text: 'Account number, role ARN, profile name or console address, from the right-click menu.',
  },
  {
    to: 'reference/keys',
    name: 'Your own entries stay yours',
    text: 'Paguri asks before it replaces a profile it did not write, and keeps a copy.',
  },
  {
    to: 'reference/command',
    name: 'A clean way out',
    text: 'One command removes keys, logins and settings from your computer.',
  },
];

/** A part of the key that runs down the page: its head, a tooth, or where it ends. */
function Step(props: {
  part: 'bow' | 'tooth' | 'end';
  title: string;
  children: ReactNode;
  figure: ReactNode;
  more: ReactNode;
}) {
  return (
    <div className={`step ${props.part}`}>
      <div className="rail" aria-hidden>
        <i className="stem" />
        <svg viewBox="0 0 120 120">
          {props.part === 'bow' && (
            <>
              <path d="M18 18H66A38 38 0 0 1 66 94H18" stroke="var(--bright)" />
              <circle cx="18" cy="18" r="13" fill="var(--bg)" stroke="var(--bright)" />
            </>
          )}
          {props.part === 'tooth' && (
            <>
              <path d="M22 18H78" stroke="var(--blue)" />
              <circle cx="90" cy="18" r="13" fill="var(--bg)" stroke="var(--blue)" />
            </>
          )}
          {props.part === 'end' && <path d="M22 18H62" stroke="var(--blue)" />}
        </svg>
      </div>
      <div className="step-text">
        <h2>{props.title}</h2>
        {props.children}
        <p className="more">{props.more}</p>
      </div>
      <div className="fig-cell">{props.figure}</div>
    </div>
  );
}

function WaysFigure() {
  return (
    <table className="fig ways">
      <tbody>
        <tr>
          <th scope="row">
            <Provider kind="sso" />
          </th>
          <td>Log in once. Every account and role you have becomes a session.</td>
        </tr>
        <tr>
          <th scope="row">
            <Provider kind="federated" />
          </th>
          <td>Log in on your company’s own page, such as Google Workspace, through SAML.</td>
        </tr>
        <tr>
          <th scope="row">
            <Provider kind="chained" />
          </th>
          <td>Take a role from another session, also in another account.</td>
        </tr>
        <tr>
          <th scope="row">
            <Provider kind="user" />
          </th>
          <td>Access keys stay in the keychain. An MFA code is asked for when AWS wants one.</td>
        </tr>
      </tbody>
    </table>
  );
}

function SwapFigure() {
  return (
    <div className="fig swap">
      <div>
        <Icon name="play" />
        <span>
          Shop Production <small>ReadOnlyAccess</small>
        </span>
        <code className="push">shop-prod</code>
        <span className="dot" />
      </div>
      <div>
        <span className="g">
          <Icon name="stop" />
        </span>
        <span>
          Shop Production <small>AdministratorAccess</small>
        </span>
        <code className="push">shop-prod</code>
        <span className="dot on" />
      </div>
      <pre>
        <span className="fine"># .sops.yaml stays as it is</span>
        {'\ncreation_rules:\n  - kms: '}
        <span className="g">arn:aws:kms:…:key/1234abcd</span>
        {'\n    aws_profile: '}
        <b>shop-prod</b>
      </pre>
    </div>
  );
}

const day: [time: string, active: boolean, text: string][] = [
  ['09:12', true, 'You start Shop Production'],
  ['10:02', true, 'New keys, ten minutes before the old ones end'],
  ['12:10', false, 'The laptop sleeps, and the keys end'],
  ['13:25', true, 'It wakes up, and the keys are new'],
  ['18:30', false, 'You stop the session. The keys are gone from the file'],
];

function DayFigure() {
  return (
    <table className="fig day">
      <tbody>
        {day.map(([time, active, text]) => (
          <tr key={time}>
            <th scope="row">{time}</th>
            <td>
              <p>
                <span className={`dot ${active ? 'on' : ''}`} />
                {text}
              </p>
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

const kept = [
  ['Login tokens and long-term keys', 'The keychain of your system'],
  ['The login on your company’s page', 'A browser profile of its own, which Paguri does not read'],
  ['Keys of an active session', 'The AWS credentials file, until the session stops'],
  ['Names, accounts and settings', 'A file without secrets'],
  ['Anything about you, on a server', 'Nothing'],
];

function KeptFigure() {
  return (
    <table className="fig kept">
      <caption>What Paguri keeps, and where</caption>
      <tbody>
        {kept.map(([what, where]) => (
          <tr key={what}>
            <th scope="row">{what}</th>
            <td>{where}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
