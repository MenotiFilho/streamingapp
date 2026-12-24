import { useState, type FormEvent } from "react";

import { stremioSignIn } from "../../core/accountLibrary";
import { explain, type ActionError } from "../../core/errors";
import { Button } from "../../kit/Button";
import { TextField } from "../../kit/TextField";
import { useShell } from "../context";
import "./browse.css";

/** The e-mail and password way into the Stremio account. */
export function MarqueeStremioSignIn({ onSignedIn }: { onSignedIn?: () => void }) {
  const { ask } = useShell();
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [error, setError] = useState<ActionError | null>(null);
  const [working, setWorking] = useState(false);

  const signIn = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (working) {
      return;
    }
    setError(null);
    setWorking(true);
    const outcome = await ask(stremioSignIn(email, password));
    setWorking(false);
    if (outcome.error) {
      setError(outcome.error);
      return;
    }
    setEmail("");
    setPassword("");
    onSignedIn?.();
  };

  return (
    <form
      className="mq-library-signin-form"
      data-region="library-stremio-form"
      data-kind="branch"
      data-label="Stremio account"
      onSubmit={signIn}
      noValidate
    >
      <TextField
        id="mq-stremio-email"
        label="Stremio email"
        // Not `type="email"`: it hides the caret from the on-screen keyboard.
        inputMode="email"
        autoCapitalize="none"
        placeholder="you@example.com"
        value={email}
        onChange={setEmail}
      />
      <TextField
        id="mq-stremio-password"
        label="Stremio password"
        masked
        placeholder="the password Stremio knows"
        value={password}
        onChange={setPassword}
      />
      <Button
        type="submit"
        kind="primary"
        size="md"
        className="mq-library-signin-submit"
        disabled={working}
      >
        Sign in
      </Button>
      {error ? (
        <p role="alert" className="mq-browse-alert" data-testid="stremio-sign-in-error">
          {explain(error)}
        </p>
      ) : null}
    </form>
  );
}
