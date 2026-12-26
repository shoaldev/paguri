import { useState } from 'react';
import { Icon } from '@/components/icon';
import { SmallMark } from '@/components/logo';
import { Provider, type ProviderKind } from '@/components/provider';

type Session = {
  name: string;
  role: string;
  provider: ProviderKind;
  profile: string;
  region: string;
  account: string;
};

const sessions: Session[] = [
  { name: 'Shop Production', role: 'ReadOnlyAccess', provider: 'sso', profile: 'shop-prod', region: 'ap-southeast-1', account: '111122223333' },
  { name: 'Shop Production', role: 'AdministratorAccess', provider: 'sso', profile: 'shop-prod', region: 'ap-southeast-1', account: '111122223333' },
  { name: 'Example Platform', role: 'Developer', provider: 'federated', profile: 'example', region: 'ap-southeast-1', account: '777788889999' },
  { name: 'Shop Staging', role: 'PowerUserAccess', provider: 'sso', profile: 'default', region: 'ap-southeast-1', account: '444455556666' },
  { name: 'Billing Audit', role: 'BillingAudit', provider: 'chained', profile: 'billing-audit', region: 'us-east-1', account: '111122223333' },
  { name: 'CI User', role: '', provider: 'user', profile: 'ci', region: 'us-east-1', account: '222233334444' },
];

/** What `aws sts get-caller-identity` says about a session. */
function arn({ account, role, provider }: Session) {
  switch (provider) {
    case 'sso':
      return `arn:aws:sts::${account}:assumed-role/AWSReservedSSO_${role}_1a2b/linh@example.com`;
    case 'federated':
      return `arn:aws:sts::${account}:assumed-role/${role}/linh@example.com`;
    case 'chained':
      return `arn:aws:sts::${account}:assumed-role/${role}/paguri-linh`;
    case 'user':
      return `arn:aws:iam::${account}:user/ci`;
  }
}

/** The main window, after `SiteHome.html` in shoal-design, and a terminal that uses what runs in it. */
export function AppWindow() {
  const [selected, setSelected] = useState(0);
  const [active, setActive] = useState([0, 3]);
  const { profile } = sessions[selected];
  const runs = active.includes(selected);

  function toggle(row: number) {
    setSelected(row);
    setActive((active) =>
      active.includes(row)
        ? active.filter((other) => other !== row)
        : // The one with the same profile stops.
          [...active.filter((other) => sessions[other].profile !== sessions[row].profile), row],
    );
  }

  return (
    <>
      <div className="app" role="group" aria-label="A sample Paguri window you can click">
        <div className="app-brand">
          <SmallMark />
          Paguri
        </div>
        <div className="app-bar">
          <Icon name="add" />
          <span className="push">
            <Icon name="filter" />
          </span>
          <div className="app-search">
            <Icon name="search" />
            <span>Search session</span>
          </div>
          <Icon name="sync" />
          <span className="push">
            <Icon name="settings" />
          </span>
        </div>

        <div className="app-side">
          <p className="on">
            <Icon name="list" />
            All Sessions
          </p>
          <p>
            <Icon name="pin" />
            Pinned
          </p>
          <p className="cap">Integrations</p>
          <p>
            <span className="dot on" />
            Example Corp
          </p>
          <p>
            <Icon name="add" />
            Add Integration
          </p>
          <p className="cap">Saved segments</p>
          <p>
            <Icon name="tag" />
            Production
          </p>
        </div>

        <div className="app-main">
          <div className="row head">
            <span />
            <span>Session</span>
            <span>Role</span>
            <span>Provider</span>
            <span>Named Profile</span>
            <span>Region</span>
            <span />
          </div>
          {sessions.map((s, row) => {
            const live = active.includes(row);
            return (
              <div
                key={`${s.name} ${s.role}`}
                className={`row ${live ? 'live' : ''} ${row === selected ? 'sel' : ''}`}
                onClick={() => setSelected(row)}
              >
                <button
                  type="button"
                  aria-label={`${live ? 'Stop' : 'Start'} ${s.name} ${s.role}`}
                  onClick={(event) => {
                    event.stopPropagation();
                    toggle(row);
                  }}
                >
                  {live ? (
                    <Icon name="stop" />
                  ) : (
                    <>
                      <span className="aws">AWS</span>
                      <span className="go">
                        <Icon name="play" />
                      </span>
                    </>
                  )}
                </button>
                <span className="name">{s.name}</span>
                <span>{s.role}</span>
                <Provider kind={s.provider} />
                <code>{s.profile}</code>
                <code className="region">{s.region}</code>
                <span className="dot" />
              </div>
            );
          })}
          <div className="app-foot">
            <button type="button" onClick={() => toggle(selected)}>
              <i>
                <Icon name={runs ? 'stop' : 'play'} />
              </i>
              {runs ? 'Stop Session' : 'Start Session'}
            </button>
            <span className="push">
              <Icon name="console" />
            </span>
            <Icon name="globe" />
            <Icon name="account" />
            <Icon name="pin" />
          </div>
        </div>
      </div>
      <Terminal profile={profile} session={sessions.find((s, row) => s.profile === profile && active.includes(row))} />
    </>
  );
}

/** `session`: the active one that has the profile. */
function Terminal({ profile, session }: { profile: string; session?: Session }) {
  const isDefault = profile === 'default';
  return (
    <div className="term" role="status" aria-label="What the terminal says">
      <pre>
        <span className="g">$</span>{' '}
        <b>aws sts get-caller-identity{isDefault ? '' : ` --profile ${profile}`}</b>
        {'\n'}
        {session ? (
          <>
            {'{\n    "Account": '}
            <span className="g">"{session.account}"</span>
            {',\n    "Arn": '}
            <span className="g">"{arn(session)}"</span>
            {'\n}'}
          </>
        ) : (
          <span className="d">
            {isDefault
              ? 'Unable to locate credentials'
              : `The config profile (${profile}) could not be found`}
          </span>
        )}
      </pre>
    </div>
  );
}
