/** The Paguri mark (`assets/brand/paguri-mark.svg`), in the colors of the theme. */
export function Mark() {
  return (
    <svg className="mark" width={24} height={24} viewBox="0 0 64 64" aria-hidden>
      <g
        transform="translate(1 -1)"
        fill="none"
        strokeLinecap="round"
        strokeLinejoin="round"
        strokeWidth="5"
      >
        <path d="M19 45.5H37M19 55H28" stroke="var(--mark-tooth)" />
        <path d="M19 55V11H33.5A11.5 11.5 0 0 1 33.5 34H19" stroke="currentColor" />
        <g fill="var(--mark-ground)" strokeWidth="3.6">
          <circle cx="19" cy="11" r="4.6" stroke="currentColor" />
          <circle cx="40" cy="45.5" r="4.6" stroke="var(--mark-tooth)" />
        </g>
      </g>
    </svg>
  );
}

/** `assets/brand/paguri-mark-small.svg`, which the window of the app has. */
export function SmallMark() {
  return (
    <svg className="mark" width={20} height={20} viewBox="0 0 64 64" aria-hidden>
      <g
        transform="translate(1 -1)"
        fill="none"
        strokeLinecap="round"
        strokeLinejoin="round"
        strokeWidth="6.5"
      >
        <path d="M19 53H34" stroke="var(--mark-tooth)" />
        <path d="M19 53V12H32.5A13 13 0 0 1 32.5 38H19" stroke="currentColor" />
      </g>
    </svg>
  );
}

export function Lockup() {
  return (
    <span className="lockup">
      <Mark />
      Paguri
    </span>
  );
}
