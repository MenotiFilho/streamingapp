/**
 * The address a phone opens to pair, with the Pairing code in it.
 *
 * The code goes in the fragment, which a browser keeps to itself: it is in no
 * request, so in no log along the way. It is the same single-use code the Host
 * has on screen, so whoever can scan it could already read it.
 */

const FIELD = "code";

/** An address as a browser opens it: the Host says `host:port`. */
export function pageUrl(address: string): string {
  return /^https?:\/\//.test(address) ? address : `http://${address}`;
}

/** The page's address, carrying the code to fill in. */
export function pairingLink(address: string, code: string): string {
  return `${pageUrl(address)}/#${new URLSearchParams({ [FIELD]: code })}`;
}

/** The code a scanned address carried, or empty. The Host judges whether it is one. */
export function scannedCode(hash: string): string {
  return new URLSearchParams(hash.replace(/^#/, "")).get(FIELD) ?? "";
}
