// SPDX-License-Identifier: GPL-3.0-or-later

package main

import "github.com/anacrolix/torrent"

// What a start on Android sets (ADR-0058 §3): a 1 GB stick shares its memory
// with the app and the Player, and the system kills whoever takes too much.
// Starting values, to be settled by measuring.
const (
	// androidMemoryLimit is soft: near it the collector works harder instead of
	// letting the heap double.
	androidMemoryLimit = 128 << 20
	// androidPeers is enough to fill a TV's connection, with fewer buffers,
	// goroutines and uTP windows than the client's 50.
	androidPeers = 30
	// androidUploadPerPeer bounds what one peer's requests may hold in memory;
	// the client's 1 MiB is 50 MiB across its peers.
	androidUploadPerPeer = 256 << 10
)

// tuneForDevice changes the swarm client's configuration where the system the
// engine is built for is a small device. A computer keeps the defaults.
func tuneForDevice(goos string, cc *torrent.ClientConfig) {
	if goos != "android" {
		return
	}
	cc.EstablishedConnsPerTorrent = androidPeers
	cc.HalfOpenConnsPerTorrent = androidPeers / 2
	cc.TotalHalfOpenConns = 50
	cc.MaxAllocPeerRequestDataPerConn = androidUploadPerPeer
}

// memoryLimit is the soft heap limit to set, or 0 to leave the runtime alone:
// off Android, and where whoever started the engine said one in GOMEMLIMIT.
func memoryLimit(goos, gomemlimit string) int64 {
	if goos != "android" || gomemlimit != "" {
		return 0
	}
	return androidMemoryLimit
}
