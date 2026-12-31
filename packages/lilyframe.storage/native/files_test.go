package main

import (
	"context"
	"encoding/json"
	"io"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"testing"
	"time"
)

// Two people who are signed in, and what one of them asks of a folder of files with these bounds.
type filesDesk struct {
	folder string
	mux    *http.ServeMux
	cookie map[string]string
}

func newFilesDesk(t *testing.T, limits string) *filesDesk {
	db, err := openDB("sqlite3", ":memory:")
	if err != nil {
		t.Fatal(err)
	}
	before, mountsBefore := current, mounts
	current, mounts = db, nil
	t.Cleanup(func() { current, mounts = before, mountsBefore; db.pool.Close() })
	if _, err := methods["accounts"]("", ""); err != nil {
		t.Fatal(err)
	}
	d := &filesDesk{t.TempDir(), http.NewServeMux(), map[string]string{}}
	for _, name := range []string{"ada", "grace"} {
		id := nonce(32)
		d.cookie[name] = "lily_session=" + id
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
	if _, err := methods["files"](d.folder, limits); err != nil {
		t.Fatal(err)
	}
	for _, register := range mounts {
		register(d.mux)
	}
	return d
}

func (d *filesDesk) ask(who, method, path string, body io.Reader) (int, string) {
	r := httptest.NewRequest(method, path, body)
	r.Header.Set("Cookie", d.cookie[who])
	r.Header.Set("Content-Type", "application/octet-stream")
	w := httptest.NewRecorder()
	d.mux.ServeHTTP(w, r)
	return w.Code, w.Body.String()
}

func (d *filesDesk) send(who string) (int, string) {
	return d.ask(who, "POST", "/files/", strings.NewReader("a file"))
}

func (d *filesDesk) of(who string) string { return filepath.Join(d.folder, fingerprint(who)) }

func TestFilesBoundsAreNumbers(t *testing.T) {
	for _, wrong := range []string{"", "8", "8 0", "8 many", "0 8"} {
		if _, err := methods["files"](t.TempDir(), wrong); err != invalid {
			t.Errorf("%q: %v", wrong, err)
		}
	}
}

// Each person has so many files, whatever the others have; one that is removed makes room, and one refused takes none.
func TestAPersonsFilesHaveAnEnd(t *testing.T) {
	d, last := newFilesDesk(t, "16 3"), ""
	for i, want := range []int{201, 201, 413, 201, 507, 507} {
		body := "a file"
		if want == 413 {
			body = "more than sixteen bytes"
		}
		code, said := d.ask("ada", "POST", "/files/", strings.NewReader(body))
		if code != want {
			t.Fatalf("the file %d: %d %s", i+1, code, said)
		}
		if code == 201 {
			last = strings.Split(said, "\"")[3]
		} else if code == 507 && !strings.Contains(said, "3 at most") {
			t.Errorf("it does not say how many: %s", said)
		}
	}
	if code, body := d.send("grace"); code != 201 {
		t.Errorf("another person's first: %d %s", code, body)
	}
	if code, _ := d.ask("ada", "DELETE", "/files/"+last, nil); code != 204 {
		t.Errorf("removing: %d", code)
	}
	if code, _ := d.send("ada"); code != 201 {
		t.Errorf("after removing one: %d", code)
	}
}

// However many come at the same moment, the end is never passed.
func TestFilesThatComeAtOnceDoNotPassTheEnd(t *testing.T) {
	for round := 0; round < 20; round++ {
		d := newFilesDesk(t, "16 3")
		d.send("ada")
		var all sync.WaitGroup
		var one sync.Mutex
		codes := map[int]int{}
		for i := 0; i < 32; i++ {
			all.Add(1)
			go func() {
				defer all.Done()
				code, _ := d.send("ada")
				one.Lock()
				defer one.Unlock()
				codes[code]++
			}()
		}
		all.Wait()
		if there, _ := os.ReadDir(d.of("ada")); len(there) != 3 || codes[201] != 2 || codes[507] != 30 {
			t.Fatalf("%d files, answers %v", len(there), codes)
		}
	}
}

// One under way has its place, and gives it back when nothing comes of it.
func TestAFileUnderWayHasAPlaceUntilItFails(t *testing.T) {
	d := newFilesDesk(t, "64 1")
	from, to := io.Pipe()
	ended := make(chan int)
	go func() { code, _ := d.ask("ada", "POST", "/files/", from); ended <- code }()
	to.Write([]byte("half"))
	if code, _ := d.send("ada"); code != 507 {
		t.Errorf("a second while it comes: %d", code)
	}
	if _, said := d.ask("ada", "GET", "/files/", nil); !strings.Contains(said, `"files":[]`) {
		t.Errorf("it is listed before it is whole: %s", said)
	}
	to.CloseWithError(io.ErrUnexpectedEOF)
	if code := <-ended; code != 408 {
		t.Errorf("it stopped: %d", code)
	}
	if there, _ := os.ReadDir(d.of("ada")); len(there) != 0 {
		t.Errorf("%d left of it", len(there))
	}
	if code, _ := d.send("ada"); code != 201 {
		t.Errorf("after it: %d", code)
	}
}

// What a program that stopped left half written takes no place and goes; what another one writes now stays; other names count for nothing.
func TestWhatIsNotAWholeFileTakesNoPlace(t *testing.T) {
	d := newFilesDesk(t, "16 1")
	os.MkdirAll(d.of("ada"), 0700)
	old, fresh := filepath.Join(d.of("ada"), nonce(16)+".part"), filepath.Join(d.of("ada"), nonce(16)+".part")
	for _, name := range []string{old, fresh, filepath.Join(d.of("ada"), ".DS_Store")} {
		if err := os.WriteFile(name, []byte("half"), 0600); err != nil {
			t.Fatal(err)
		}
	}
	os.Chtimes(old, time.Time{}, time.Now().Add(-2*leftAfter))
	if code, said := d.send("ada"); code != 201 {
		t.Fatalf("beside them: %d %s", code, said)
	}
	base, err := os.OpenRoot(d.folder)
	if err != nil {
		t.Fatal(err)
	}
	defer base.Close()
	sweep(base)
	if _, err := os.Stat(old); !os.IsNotExist(err) {
		t.Errorf("what was left is still there: %v", err)
	}
	if _, err := os.Stat(fresh); err != nil {
		t.Errorf("what is being written: %v", err)
	}
	if there, _ := os.ReadDir(d.of("ada")); len(there) != 3 {
		t.Errorf("%d names", len(there))
	}
	if code, _ := d.send("ada"); code != 507 {
		t.Errorf("one more: %d", code)
	}
}

// A person sees which files they have, the last one first, and nobody else's.
func TestAPersonListsTheirFiles(t *testing.T) {
	d := newFilesDesk(t, "16 5")
	listed := func(who string) (said struct {
		Files []kept `json:"files"`
		Most  int    `json:"most"`
	}) {
		code, body := d.ask(who, "GET", "/files/", nil)
		if err := json.Unmarshal([]byte(body), &said); code != 200 || err != nil {
			t.Fatalf("%d %s %v", code, body, err)
		}
		return said
	}
	if said := listed("ada"); said.Files == nil || len(said.Files) != 0 || said.Most != 5 {
		t.Errorf("before any: %+v", said)
	}
	d.send("ada")
	first := listed("ada").Files[0]
	os.Chtimes(filepath.Join(d.of("ada"), first.ID), time.Time{}, time.Now().Add(-time.Minute))
	d.ask("ada", "POST", "/files/", strings.NewReader("four"))
	said := listed("ada").Files
	if len(said) != 2 || said[0].Bytes != 4 || said[1].ID != first.ID || said[1].Bytes != 6 || said[1].At >= said[0].At {
		t.Errorf("two: %+v", said)
	}
	if code, body := d.ask("ada", "GET", "/files/"+said[0].ID, nil); code != 200 || body != "four" {
		t.Errorf("one of them: %d %s", code, body)
	}
	if said := listed("grace"); len(said.Files) != 0 {
		t.Errorf("another person's: %+v", said)
	}
	if code, _ := d.ask("nobody", "GET", "/files/", nil); code != 401 {
		t.Errorf("without a session: %d", code)
	}
}
