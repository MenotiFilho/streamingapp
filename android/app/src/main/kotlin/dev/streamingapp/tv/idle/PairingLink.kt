package dev.streamingapp.tv.idle

import java.net.URLEncoder

// The window's `src/core/pairingLink.ts`: a phone reads the same from either.

/** An address as a browser opens it: the Host says `host:port`. */
fun pageUrl(address: String): String =
    if (address.startsWith("http://") || address.startsWith("https://")) address else "http://$address"

/** The page's address, carrying the code in the fragment, which reaches no log. */
fun pairingLink(address: String, code: String): String =
    "${pageUrl(address)}/#code=${URLEncoder.encode(code, "UTF-8")}"
