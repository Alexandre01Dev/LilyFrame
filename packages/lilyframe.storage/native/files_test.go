package main

import (
	"context"
	"io"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"time"
)

// Each person has so many files, whatever the others have; one that is removed makes room.
func TestAPersonsFilesHaveAnEnd(t *testing.T) {
	db, err := openDB("sqlite3", ":memory:")
	if err != nil {
		t.Fatal(err)
	}
	before, mountsBefore := current, mounts
	current, mounts = db, nil
	defer func() { current, mounts = before, mountsBefore; db.pool.Close() }()
	if _, err := methods["accounts"]("", ""); err != nil {
		t.Fatal(err)
	}
	cookies := map[string]string{}
	for _, name := range []string{"ada", "grace"} {
		id := nonce(32)
		cookies[name] = "lily_session=" + id
		for _, step := range []struct {
			sql  string
			with []any
		}{
			{"INSERT INTO lily_users(principal,salt,proof) VALUES(?,?,?)", []any{name, "s", "p"}},
			{"INSERT INTO lily_sessions(ticket,principal,expires) VALUES(?,?,?)", []any{fingerprint(id), name, time.Now().Add(time.Hour).Unix()}},
		} {
			if _, err := db.pool.ExecContext(context.Background(), step.sql, step.with...); err != nil {
				t.Fatal(err)
			}
		}
	}
	for _, wrong := range []string{"", "8", "8 0", "8 many", "0 8"} {
		if _, err := methods["files"](t.TempDir(), wrong); err != invalid {
			t.Errorf("%q: %v", wrong, err)
		}
	}
	if _, err := methods["files"](t.TempDir(), "16 3"); err != nil {
		t.Fatal(err)
	}
	mux := http.NewServeMux()
	for _, register := range mounts {
		register(mux)
	}
	ask := func(who, method, path string) (int, string) {
		r := httptest.NewRequest(method, path, strings.NewReader("a file"))
		r.Header.Set("Cookie", cookies[who])
		r.Header.Set("Content-Type", "application/octet-stream")
		w := httptest.NewRecorder()
		mux.ServeHTTP(w, r)
		body, _ := io.ReadAll(w.Body)
		return w.Code, string(body)
	}
	last := ""
	for i, want := range []int{201, 201, 201, 507, 507} {
		code, body := ask("ada", "POST", "/files/")
		if code != want {
			t.Fatalf("the file %d: %d %s", i+1, code, body)
		}
		if code == 201 {
			last = strings.Split(body, "\"")[3]
		}
	}
	if code, body := ask("grace", "POST", "/files/"); code != 201 {
		t.Errorf("another person's first: %d %s", code, body)
	}
	if code, _ := ask("ada", "DELETE", "/files/"+last); code != 204 {
		t.Errorf("removing: %d", code)
	}
	if code, _ := ask("ada", "POST", "/files/"); code != 201 {
		t.Errorf("after removing one: %d", code)
	}
}
