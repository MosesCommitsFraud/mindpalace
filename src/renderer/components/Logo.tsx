/** Brand mark: stacked cards (notes that pile up and get sorted). */
export function AppLogo({ size = 22 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 32 32" aria-hidden="true" className="shrink-0">
      <rect width="32" height="32" rx="8" fill="oklch(0.571 0.21 264)" />
      <rect x="9" y="6.5" width="14" height="5" rx="1.6" fill="#fff" fillOpacity=".45" />
      <rect x="7.5" y="11" width="17" height="5.5" rx="1.8" fill="#fff" fillOpacity=".7" />
      <rect x="6" y="16" width="20" height="10" rx="2.2" fill="#fff" />
    </svg>
  );
}
