const providers = {
  sso: ['AWS Single Sign-On', 'var(--blue)'],
  federated: ['IAM Role Federated', 'var(--cyan)'],
  chained: ['IAM Role Chained', 'var(--purple)'],
  user: ['IAM User', 'var(--orange)'],
} as const;

export type ProviderKind = keyof typeof providers;

/** How a session gets its keys, named and colored as in the app. */
export function Provider({ kind }: { kind: ProviderKind }) {
  const [name, color] = providers[kind];
  const background = `color-mix(in srgb, ${color} 15%, transparent)`;
  return (
    <span className="pill" style={{ color, background }}>
      {name}
    </span>
  );
}
