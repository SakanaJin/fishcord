import { useCallback, useState } from "react";
import { ApiError } from "@/api/client";

/**
 * Wraps a form submit: tracks "in flight" and keeps the error so the form can show it.
 *   const { run, pending, error } = useSubmit(async () => { await doThing(); });
 *   <form onSubmit={(e) => { e.preventDefault(); run(); }}>
 */
export function useSubmit(action: () => Promise<void>) {
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<ApiError | Error | null>(null);

  const run = useCallback(async () => {
    setPending(true);
    setError(null);
    try {
      await action();
    } catch (e) {
      setError(e instanceof Error ? e : new Error("Something went wrong."));
    } finally {
      setPending(false);
    }
  }, [action]);

  /** errors the backend attached to one field, e.g. fieldErrors("password") */
  const fieldErrors = (field: string): string[] => (error instanceof ApiError ? (error.formErrors[field] ?? []) : []);

  /** the message to show above the form: everything that isn't pinned to a field we render */
  const formMessage = (fields: string[]): string | null => {
    if (!error) return null;
    if (!(error instanceof ApiError)) return error.message;
    const leftover = Object.entries(error.formErrors)
      .filter(([f]) => !fields.includes(f))
      .flatMap(([, msgs]) => msgs);
    const all = [...error.errors, ...leftover];
    return all.length ? all.join(" ") : Object.keys(error.formErrors).length ? null : error.message;
  };

  return { run, pending, error, fieldErrors, formMessage };
}
