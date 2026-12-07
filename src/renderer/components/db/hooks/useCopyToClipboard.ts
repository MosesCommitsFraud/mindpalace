import * as React from "react";

// Simplified stand-in for DevBench's useCopyToClipboard (same return shape).
export interface ClipboardTarget {
  readonly target: string;
  readonly unavailableMessage: string;
  readonly failureMessage: string;
}

export function useCopyToClipboard(options: { target?: ClipboardTarget; timeout?: number } = {}) {
  const { timeout = 2000 } = options;
  const [isCopied, setIsCopied] = React.useState(false);
  const timer = React.useRef<number | null>(null);

  React.useEffect(
    () => () => {
      if (timer.current !== null) window.clearTimeout(timer.current);
    },
    [],
  );

  const copyToClipboard = React.useCallback(
    (text: string) => {
      void navigator.clipboard?.writeText(text).then(
        () => {
          setIsCopied(true);
          if (timer.current !== null) window.clearTimeout(timer.current);
          timer.current = window.setTimeout(() => setIsCopied(false), timeout);
        },
        (error: unknown) => console.error(options.target?.failureMessage ?? "Copy failed.", error),
      );
    },
    [timeout, options.target],
  );

  return { copyToClipboard, isCopied };
}
