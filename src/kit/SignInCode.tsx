import { CODE_NO_LINK, announcement, timeLeft, type CodeSignIn } from "../core/stremioCode";
import { QrCode } from "./QrCode";

/**
 * The state of a Sign-in code (ADR-0059), in the Pairing card's dress: the
 * code, the QR code of its page and the time left. Each client draws its own
 * buttons under it.
 */
export function SignInCode({
  state,
  secondsLeft,
  hint,
}: {
  state: CodeSignIn;
  secondsLeft: number;
  /** Where to open the page from, in the client's words. */
  hint: string;
}) {
  return (
    <>
      {/* Always mounted, so a change of state is announced. The time is not in it. */}
      <p className="mq-c7-signin-status" role="status">
        {state.kind === "waiting" && state.link === null ? "" : announcement(state)}
      </p>
      {state.kind === "waiting" ? (
        <div className="mq-c7-pairing mq-c7-signin">
          <div className="mq-c7-pairing-code">
            <span className="mq-c7-pairing-overline">Stremio code</span>
            <div
              className="mq-c7-pairing-cells"
              role="img"
              aria-label={`Stremio code ${Array.from(state.code).join(" ")}`}
            >
              {Array.from(state.code).map((character, index) => (
                <span key={index} className="mq-c7-pairing-cell">
                  {character}
                </span>
              ))}
            </div>
          </div>
          <div className="mq-c7-pairing-where">
            {state.link === null ? (
              <span className="mq-c7-pairing-hint" role="alert">
                {CODE_NO_LINK}
              </span>
            ) : (
              <>
                <span className="mq-c7-pairing-hint">{hint}</span>
                <span className="mq-c7-pairing-address">{state.link}</span>
                <span className="mq-c7-pairing-note">
                  Sign in there and approve. This screen follows on its own.
                </span>
              </>
            )}
            <span className="mq-c7-pairing-note">Time left {timeLeft(secondsLeft)}</span>
          </div>
          {state.link === null ? null : (
            <QrCode text={state.link} label="QR code for Stremio's sign-in page" />
          )}
        </div>
      ) : null}
    </>
  );
}
