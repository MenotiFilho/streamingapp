// SPDX-License-Identifier: GPL-3.0-or-later

package main

import (
	"testing"

	"github.com/anacrolix/torrent"
)

func TestAnAndroidStartTakesLessMemory(t *testing.T) {
	cc := torrent.NewDefaultClientConfig()
	tuneForDevice("android", cc)

	got := [4]int{cc.EstablishedConnsPerTorrent, cc.HalfOpenConnsPerTorrent, cc.TotalHalfOpenConns, cc.MaxAllocPeerRequestDataPerConn}
	if want := [4]int{30, 15, 50, 256 << 10}; got != want {
		t.Fatalf("got %v, want %v", got, want)
	}
}

func TestAComputerKeepsTheSwarmClientsDefaults(t *testing.T) {
	for _, goos := range []string{"linux", "windows"} {
		cc, untouched := torrent.NewDefaultClientConfig(), torrent.NewDefaultClientConfig()
		tuneForDevice(goos, cc)
		if cc.EstablishedConnsPerTorrent != untouched.EstablishedConnsPerTorrent ||
			cc.MaxAllocPeerRequestDataPerConn != untouched.MaxAllocPeerRequestDataPerConn {
			t.Fatalf("%s: the defaults were changed", goos)
		}
	}
}

func TestOnlyAndroidSetsAMemoryLimitAndGOMEMLIMITWins(t *testing.T) {
	for _, c := range []struct {
		goos, env string
		want      int64
	}{
		{"android", "", 128 << 20},
		{"android", "64MiB", 0},
		{"linux", "", 0},
		{"windows", "", 0},
	} {
		if got := memoryLimit(c.goos, c.env); got != c.want {
			t.Errorf("memoryLimit(%q, %q) = %d, want %d", c.goos, c.env, got, c.want)
		}
	}
}
