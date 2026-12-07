import { useEffect, useRef, useState } from "react";

import type { ProviderId } from "../../../shared/api";
import { refreshStatus, useProviders } from "../../lib/providers";

const POLL_MS = 4_000;
const GIVE_UP_MS = 3 * 60_000;

/**
 * Mindpalace's counterpart to DevBench's provider auth flow: sign-in runs in a
 * console window (window.mindpalace.providers.login), so the card polls the
 * status until the account changes, the user cancels, or it gives up.
 */
export function useProviderLogin(id: ProviderId) {
  const auth = useProviders((p) => p.status?.find((s) => s.id === id)?.auth);
  const [awaiting, setAwaiting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const before = useRef<string>("");
  const timer = useRef<number | null>(null);
  const started = useRef(0);

  const key = auth ? `${auth.status}:${auth.account ?? ""}` : "";

  const stop = () => {
    if (timer.current !== null) window.clearInterval(timer.current);
    timer.current = null;
    setAwaiting(false);
  };

  // The account changed (signed in, or switched): the console flow is done.
  const signedInNow = awaiting && key !== before.current && auth?.status === "authenticated";
  useEffect(() => {
    if (signedInNow) stop();
  }, [signedInNow]);

  useEffect(() => () => {
    if (timer.current !== null) window.clearInterval(timer.current);
  }, []);

  const start = async () => {
    if (awaiting) return;
    setError(null);
    before.current = key;
    started.current = Date.now();
    setAwaiting(true);
    try {
      await window.mindpalace.providers.login(id);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Die Anmeldung konnte nicht gestartet werden.");
      setAwaiting(false);
      return;
    }
    if (timer.current !== null) window.clearInterval(timer.current);
    timer.current = window.setInterval(() => {
      if (Date.now() - started.current > GIVE_UP_MS) {
        stop();
        return;
      }
      void refreshStatus();
    }, POLL_MS);
  };

  return { awaiting, error, start, cancel: stop };
}
