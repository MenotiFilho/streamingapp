import { pageUrl, pairingLink } from "../core/pairingLink";
import { cx } from "./cx";
import { QrCode } from "./QrCode";

/** How many characters a Pairing code is (`host-core`'s `PAIRING_CODE_LEN`). */
export const PAIRING_CELLS = 6;

/**
 * A Pairing code as six cells. Case, spaces and hyphens are how somebody wrote
 * it and not part of it, as the Host reads one; a short code leaves its last
 * cells empty, and nothing past the sixth character is drawn.
 */
export function pairingCells(code: string): string[] {
  const spelled = Array.from(code.replace(/[\s-]/g, "").toUpperCase());
  return Array.from({ length: PAIRING_CELLS }, (_, index) => spelled[index] ?? "");
}

export type PairingCodeProps = {
  /** The code the Host is showing. */
  code: string;
  /** The Host's address on the network, as it says it; null when it serves none. */
  address: string | null;
  /** Where else it answers, on a machine on more than one local network. */
  otherAddresses?: string[];
  /**
   * The same place by name, where the Host announces one. It outlives a change
   * of address, but not every device resolves it, so it is never the QR code's.
   */
  namedAddress?: string;
  className?: string;
};

/** What a phone needs to pair: the Host's address and the single-use code. */
export function PairingCode({
  code,
  address,
  otherAddresses = [],
  namedAddress,
  className,
}: PairingCodeProps) {
  const cells = pairingCells(code);

  return (
    <div className={cx("mq-c7-pairing", className)}>
      <div className="mq-c7-pairing-code">
        <span className="mq-c7-pairing-overline">Pairing code</span>
        <div
          className="mq-c7-pairing-cells"
          role="img"
          aria-label={`Pairing code ${cells.filter(Boolean).join(" ")}`}
        >
          {cells.map((character, index) => (
            <span key={index} className="mq-c7-pairing-cell">
              {character}
            </span>
          ))}
        </div>
      </div>
      <div className="mq-c7-pairing-where">
        {address === null ? (
          <span className="mq-c7-pairing-hint">This Host is not serving the network.</span>
        ) : (
          <>
            <span className="mq-c7-pairing-hint">On the phone, scan or open</span>
            <span className="mq-c7-pairing-address">{pageUrl(address)}</span>
            {otherAddresses.map((other) => (
              <span key={other} className="mq-c7-pairing-note">
                On another network, open{" "}
                <span className="mq-c7-pairing-fallback">{pageUrl(other)}</span>
              </span>
            ))}
            {namedAddress ? (
              <span className="mq-c7-pairing-note">
                Some devices also open{" "}
                <span className="mq-c7-pairing-fallback">{pageUrl(namedAddress)}</span>
              </span>
            ) : null}
            <span className="mq-c7-pairing-note">
              Scanning fills this code in. It works once, then changes.
            </span>
          </>
        )}
      </div>
      {address === null ? null : <QrCode text={pairingLink(address, code)} label={`QR code for ${pageUrl(address)}`} />}
    </div>
  );
}
