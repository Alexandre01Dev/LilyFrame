package main

import (
	"context"
	"fmt"
	"io"
	"net"
	"net/http"
	"net/http/httptest"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"
)

const work = 10 * time.Millisecond

// A server of one thread, as Froglet's: a sign-in takes `work` of it, whether its visitor waits or not.
type oneThread struct {
	mu                 sync.Mutex
	asked, now, atOnce atomic.Int64
}

func (s *oneThread) ServeHTTP(w http.ResponseWriter, r *http.Request) {
	signIn := strings.HasPrefix(r.URL.Path, "/session/")
	if signIn {
		s.asked.Add(1)
		n := s.now.Add(1)
		for most := s.atOnce.Load(); n > most && !s.atOnce.CompareAndSwap(most, n); most = s.atOnce.Load() {
		}
		defer s.now.Add(-1)
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	if signIn {
		time.Sleep(work)
	}
	io.Copy(w, r.Body)
}

func gateway(t *testing.T) (*oneThread, string) {
	t.Helper()
	t.Setenv("LILY_ADDR", "127.0.0.1:0")
	t.Setenv("LILY_DEV_HTTP", "1")
	inner := &oneThread{}
	server := httptest.NewServer(inner)
	url, err := methods["serve"](server.URL, "")
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { methods["shutdown"]("", ""); server.Close() })
	return inner, url
}

func signIn(ctx context.Context, url, body string) (int, string) {
	r, _ := http.NewRequestWithContext(ctx, "POST", url, strings.NewReader(body))
	reply, err := http.DefaultClient.Do(r)
	if err != nil {
		return 0, err.Error()
	}
	defer reply.Body.Close()
	said, _ := io.ReadAll(reply.Body)
	return reply.StatusCode, string(said)
}

// A hundred who sign in at once, by every way to write the address: whoever is signed in is served meanwhile.
func TestAFloodOfSignInsLeavesTheOthersServed(t *testing.T) {
	inner, url := gateway(t)
	var all sync.WaitGroup
	var passed, refused atomic.Int64
	for i := range 100 {
		at := []string{"/session/login", "/session/new", "/session/login/", "/session%2Flogin"}[i%4]
		all.Go(func() {
			switch code, said := signIn(context.Background(), url+at, "me"); {
			case code == 200 && said == "me":
				passed.Add(1)
			case code == 429 && said == "{\"error\":\"try_later\"}":
				refused.Add(1)
			default:
				t.Errorf("%s: %d %s", at, code, said)
			}
		})
	}
	time.Sleep(5 * work)
	longest := time.Duration(0)
	for range 40 {
		start := time.Now()
		reply, err := http.Get(url + "/notes")
		if err != nil || reply.StatusCode != 200 {
			t.Fatal(reply, err)
		}
		reply.Body.Close()
		longest = max(longest, time.Since(start))
		time.Sleep(work / 2)
	}
	all.Wait()
	t.Logf("%d passed, %d were told to come later; the longest wait of the others: %v", passed.Load(), refused.Load(), longest)
	if longest > 15*work {
		t.Errorf("somebody signed in waited %v", longest)
	}
	if n := inner.atOnce.Load(); n != 1 {
		t.Errorf("%d sign-ins at once", n)
	}
	if passed.Load() < mostWaiting || refused.Load() == 0 {
		t.Errorf("%d passed, %d refused", passed.Load(), refused.Load())
	}
}

// Those who leave at once do not make it take the next before it has done with them.
func TestLeavingDoesNotFreeTheTurn(t *testing.T) {
	inner, url := gateway(t)
	var all sync.WaitGroup
	for range 40 {
		all.Go(func() {
			ctx, cancel := context.WithTimeout(context.Background(), work/2)
			defer cancel()
			signIn(ctx, url+"/session/login", "me")
		})
	}
	all.Wait()
	if code, _ := signIn(context.Background(), url+"/session/login", "me"); code != 200 {
		t.Errorf("%d for who stays", code)
	}
	if n := inner.atOnce.Load(); n != 1 {
		t.Errorf("%d sign-ins at once, of %d", n, inner.asked.Load())
	}
}

// Who says their name slowly keeps nobody waiting, and nobody says a long one.
func TestASlowOrLongSignIn(t *testing.T) {
	inner, url := gateway(t)
	slow, err := net.Dial("tcp", strings.TrimPrefix(url, "http://"))
	if err != nil {
		t.Fatal(err)
	}
	defer slow.Close()
	fmt.Fprintf(slow, "POST /session/login HTTP/1.1\r\nHost: %s\r\nContent-Length: 100\r\n\r\n{", strings.TrimPrefix(url, "http://"))
	time.Sleep(5 * work)
	start := time.Now()
	if code, _ := signIn(context.Background(), url+"/session/login", "me"); code != 200 || time.Since(start) > time.Second {
		t.Errorf("%d after %v", code, time.Since(start))
	}
	if code, _ := signIn(context.Background(), url+"/session/login", strings.Repeat("x", longestSignIn+1)); code != 413 {
		t.Errorf("%d for a long one", code)
	}
	if n := inner.asked.Load(); n != 1 {
		t.Errorf("%d reached the server", n)
	}
}

func TestWhoAVisitorIs(t *testing.T) {
	for _, c := range []struct {
		says, connection string
		forwarded        []string
		want             string
	}{
		// Nobody has said: no address is gone by.
		{"", "203.0.113.7:4000", []string{"198.51.100.1"}, ""},
		{"connection", "203.0.113.7:4000", []string{"198.51.100.1"}, "203.0.113.7"},
		{"connection", "127.0.0.1:4000", nil, ""},
		{"connection", "[::1]:4000", nil, ""},
		{"connection", "[::ffff:203.0.113.7]:4000", nil, "203.0.113.7"},
		{"connection", "[2001:db8:1:2:3:4:5:6]:4000", nil, "2001:db8:1:2::/64"},
		// The proxy's word is the last one; what is before it is the visitor's.
		{"forwarded", "127.0.0.1:4000", []string{"192.0.2.1, 203.0.113.7"}, "203.0.113.7"},
		{"forwarded", "127.0.0.1:4000", []string{"192.0.2.1", "203.0.113.7"}, "203.0.113.7"},
		{"forwarded", "127.0.0.1:4000", []string{"2001:db8:1:2:9::1"}, "2001:db8:1:2::/64"},
		{"forwarded", "127.0.0.1:4000", nil, ""},
		{"forwarded", "127.0.0.1:4000", []string{"unknown"}, ""},
	} {
		t.Setenv("LILY_VISITOR", c.says)
		r := &http.Request{RemoteAddr: c.connection, Header: http.Header{}}
		if c.forwarded != nil {
			r.Header["X-Forwarded-For"] = c.forwarded
		}
		if got := visitor(r); got != c.want {
			t.Errorf("%+v: %q", c, got)
		}
	}
	t.Setenv("LILY_VISITOR", "header")
	if _, err := methods["serve"]("http://127.0.0.1:1", "127.0.0.1:0"); err != invalid {
		t.Errorf("a word that is none: %v", err)
	}
}

// One address has so many a minute; another is not held to them.
func TestOneAddressIsHeldToItsOwn(t *testing.T) {
	t.Setenv("LILY_VISITOR", "forwarded")
	_, url := gateway(t)
	come := func(from string) int {
		r, _ := http.NewRequest("POST", url+"/session/login", strings.NewReader("me"))
		r.Header.Set("X-Forwarded-For", "10.0.0.1, "+from)
		reply, err := http.DefaultClient.Do(r)
		if err != nil {
			t.Fatal(err)
		}
		reply.Body.Close()
		return reply.StatusCode
	}
	for i := range mostFromOne + 3 {
		if code := come("203.0.113.7"); (code == 200) != (i < mostFromOne) {
			t.Fatalf("%d at the time %d", code, i+1)
		}
	}
	if code := come("203.0.113.8"); code != 200 {
		t.Errorf("%d for another", code)
	}
}
