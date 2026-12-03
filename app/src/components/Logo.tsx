// Brand mark: rounded square with the brand gradient and a chat bubble.

export function Logo({ size = 56 }: { size?: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 64 64"
      role="img"
      aria-label="myShared"
      className="logo"
    >
      <defs>
        <linearGradient id="myshared-logo-gradient" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0%" stopColor="var(--accent)" />
          <stop offset="100%" stopColor="var(--accent-2)" />
        </linearGradient>
      </defs>
      <rect width="64" height="64" rx="16" fill="url(#myshared-logo-gradient)" />
      <path
        d="M18 22a6 6 0 0 1 6-6h16a6 6 0 0 1 6 6v12a6 6 0 0 1-6 6H29l-8 7v-7h-3z"
        fill="var(--on-accent)"
        opacity="0.96"
      />
      <circle cx="27" cy="28" r="3" fill="var(--accent)" />
      <circle cx="37" cy="28" r="3" fill="var(--accent-2)" />
    </svg>
  );
}
