package main

import (
	"bytes"
	"context"
	"io"
	"net/http"
	"net/netip"
	"os"
	"path"
	"strings"
	"sync/atomic"
	"time"
)

// A sign-in makes the server work for tens of milliseconds on the one thread that answers everybody, whoever asks. So they reach it
// one at a time, and it then rests from them for as long as that one took: half of it at least is for the others, however many ask.
type turnstile struct {
	turn    chan struct{}
	waiting atomic.Int64
	from    tally
}

const (
	mostWaiting = 64
	longestWait = 8 * time.Second
	longestTurn = 20 * time.Second
	// In a minute. (The people of an office may have one address together.)
	mostFromOne = 30
	// Of a name and a password.
	longestSignIn = 4096
)

func newTurnstile() *turnstile { return &turnstile{turn: make(chan struct{}, 1)} }

// The two of lilyframe.auth, by every way to write them that its server takes for them.
func signsIn(r *http.Request) bool {
	at := path.Clean(r.URL.Path)
	return r.Method == http.MethodPost && (at == "/session/login" || at == "/session/new")
}

// The address of a visitor as one who can know it says it, or "" where nobody does. Which one is a visitor's cannot be told from here:
// behind a proxy the connection is the proxy's, the same for all, and X-Forwarded-For begins with whatever the visitor wrote. So
// LILY_VISITOR says it: `connection` where visitors reach this server themselves, `forwarded` where a proxy adds the address it saw at
// the end of X-Forwarded-For. (An IPv6 network of 64 bits is one visitor: it has as many addresses as it likes.)
func visitor(r *http.Request) string {
	said := ""
	switch os.Getenv("LILY_VISITOR") {
	case "connection":
		// (From this very machine it is a proxy's.)
		if at, err := netip.ParseAddrPort(r.RemoteAddr); err == nil && !at.Addr().Unmap().IsLoopback() {
			said = at.Addr().String()
		}
	case "forwarded":
		if all := r.Header.Values("X-Forwarded-For"); len(all) > 0 {
			last := all[len(all)-1]
			said = strings.TrimSpace(last[strings.LastIndex(last, ",")+1:])
		}
	}
	ip, err := netip.ParseAddr(said)
	if err != nil {
		return ""
	}
	if ip = ip.Unmap().WithZone(""); ip.Is6() {
		network, _ := ip.Prefix(64)
		return network.String()
	}
	return ip.String()
}

func later(w http.ResponseWriter) {
	w.Header().Set("Content-Type", "application/json")
	w.Header().Set("Retry-After", "10")
	w.WriteHeader(http.StatusTooManyRequests)
	io.WriteString(w, "{\"error\":\"try_later\"}")
}

// Hands a sign-in to `next` when its turn comes. What it says is read before, so that a slow visitor keeps nobody waiting; and it is
// waited for even if they leave, for the server works on.
func (t *turnstile) pass(w http.ResponseWriter, r *http.Request, next http.Handler) {
	if from := visitor(r); from != "" && t.from.count(from, time.Now()) > mostFromOne {
		later(w)
		return
	}
	body, err := io.ReadAll(http.MaxBytesReader(w, r.Body, longestSignIn))
	if err != nil {
		http.Error(w, "body too large", http.StatusRequestEntityTooLarge)
		return
	}
	if t.waiting.Add(1) > mostWaiting {
		t.waiting.Add(-1)
		later(w)
		return
	}
	limit := time.NewTimer(longestWait)
	defer limit.Stop()
	select {
	case t.turn <- struct{}{}:
		t.waiting.Add(-1)
	case <-limit.C:
		t.waiting.Add(-1)
		later(w)
		return
	case <-r.Context().Done():
		t.waiting.Add(-1)
		return
	}
	start := time.Now()
	defer func() { time.AfterFunc(time.Since(start), func() { <-t.turn }) }()
	ctx, cancel := context.WithTimeout(context.WithoutCancel(r.Context()), longestTurn)
	defer cancel()
	r = r.WithContext(ctx)
	r.Body = io.NopCloser(bytes.NewReader(body))
	r.TransferEncoding = nil
	r.ContentLength = int64(len(body))
	next.ServeHTTP(w, r)
}
