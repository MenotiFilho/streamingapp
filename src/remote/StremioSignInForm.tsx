import { useState, type FormEvent } from "react";

import { explain, type ActionError } from "../core/errors";
import type { Session } from "../core/session";
import { TextField } from "../kit/TextField";
import { PhoneButton } from "../kit/phone/controls";
import {
  STREMIO_EMAIL_LABEL,
  STREMIO_EMAIL_PLACEHOLDER,
  STREMIO_PASSWORD_LABEL,
  STREMIO_PASSWORD_PLACEHOLDER,
  STREMIO_SIGN_IN,
  signInRequest,
} from "./settingsScreen";

/** The e-mail and password way into the Stremio account. */
export function StremioSignInForm({
  session,
  onSignedIn,
}: {
  session: Session;
  onSignedIn?: () => void;
}) {
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [error, setError] = useState<ActionError | null>(null);
  const [pending, setPending] = useState(false);

  const submit = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    const action = signInRequest(email, password);
    if (!action || pending) {
      return;
    }
    setError(null);
    setPending(true);
    const outcome = await session.ask(action);
    setPending(false);
    if (outcome.interrupted) {
      return;
    }
    if (outcome.error) {
      setError(outcome.error);
      return;
    }
    setEmail("");
    setPassword("");
    onSignedIn?.();
  };

  return (
    <form className="mq-remote-settings-group" onSubmit={submit}>
      <TextField
        label={STREMIO_EMAIL_LABEL}
        type="email"
        autoComplete="email"
        placeholder={STREMIO_EMAIL_PLACEHOLDER}
        value={email}
        onChange={setEmail}
        disabled={pending}
      />
      <TextField
        label={STREMIO_PASSWORD_LABEL}
        type="password"
        autoComplete="current-password"
        placeholder={STREMIO_PASSWORD_PLACEHOLDER}
        value={password}
        onChange={setPassword}
        disabled={pending}
      />
      {error ? (
        <p role="alert" className="mq-remote-inline-error">
          {explain(error)}
        </p>
      ) : null}
      <PhoneButton type="submit" kind="primary" disabled={pending}>
        {pending ? "Signing in…" : STREMIO_SIGN_IN}
      </PhoneButton>
    </form>
  );
}
