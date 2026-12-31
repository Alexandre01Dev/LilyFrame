package main

import (
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"os"
	"path/filepath"
	"regexp"
	"sort"
	"strconv"
	"strings"
	"sync"
	"time"
)

var fileKey = regexp.MustCompile("^[a-f0-9]{32}$")

// A file is written under its id and this, and has its name once it is whole. One that nothing was added to for so long was left there by a
// program that stopped: it takes no place, and `sweep` takes it away.
const underWay, leftAfter = ".part", time.Hour

// The files that come to each person's folder through this program: they take their places before their bytes do, so that a person's end
// is never passed. (By one program: two that share a folder know nothing of what comes to the other.)
type arrivals struct {
	sync.Mutex
	coming map[string]int
}

// A person's own, one lock for some of them: counting a folder of many files holds up few others.
type places [64]arrivals

func (p *places) of(folder string) *arrivals {
	return &p[(int(folder[0])*31+int(folder[1]))%len(p)]
}

// A place for one more, when the folder has fewer than `most` whole files and files under way.
func (p *places) take(base *os.Root, folder string, most int) (bool, error) {
	a := p.of(folder)
	a.Lock()
	defer a.Unlock()
	if a.coming[folder] >= most {
		return false, nil
	}
	held, err := holds(base, folder, most-a.coming[folder])
	if err != nil || held {
		return false, err
	}
	if a.coming == nil {
		a.coming = map[string]int{}
	}
	a.coming[folder]++
	return true, nil
}

// The place is given back, once `named` has made a whole file of it (nil: nothing came of it).
func (p *places) leave(folder string, named func() error) (err error) {
	a := p.of(folder)
	a.Lock()
	defer a.Unlock()
	if named != nil {
		err = named()
	}
	if a.coming[folder]--; a.coming[folder] <= 0 {
		delete(a.coming, folder)
	}
	return err
}

// Whether a folder has `most` whole files or more. Another name than an id's counts for nothing.
func holds(base *os.Root, folder string, most int) (bool, error) {
	f, err := base.Open(folder)
	if err != nil {
		return false, err
	}
	defer f.Close()
	for whole := 0; ; {
		names, err := f.Readdirnames(1024)
		for _, name := range names {
			if fileKey.MatchString(name) {
				if whole++; whole >= most {
					return true, nil
				}
			}
		}
		if err == io.EOF {
			return false, nil
		} else if err != nil {
			return false, err
		}
	}
}

// Takes away what programs that stopped left half written, in everybody's folder.
func sweep(base *os.Root) {
	for _, folder := range namesIn(base, ".") {
		for _, name := range namesIn(base, folder) {
			if id, part := strings.CutSuffix(name, underWay); part && fileKey.MatchString(id) {
				at := filepath.Join(folder, name)
				if info, err := base.Lstat(at); err == nil && time.Since(info.ModTime()) > leftAfter {
					base.Remove(at)
				}
			}
		}
	}
}

func namesIn(base *os.Root, folder string) []string {
	f, err := base.Open(folder)
	if err != nil {
		return nil
	}
	defer f.Close()
	names, _ := f.Readdirnames(-1)
	return names
}

// What a person sends, and why it stopped before its end: a slow line, a sender who left. The disk's troubles are the server's own.
type sent struct {
	io.Reader
	stopped error
}

func (s *sent) Read(into []byte) (int, error) {
	n, err := s.Reader.Read(into)
	if err != nil && err != io.EOF {
		s.stopped = err
	}
	return n, err
}

type kept struct {
	ID    string `json:"id"`
	Bytes int64  `json:"bytes"`
	At    int64  `json:"at"`
}

// A person's whole files, the last one first.
func list(base *os.Root, folder string) ([]kept, error) {
	files := []kept{}
	f, err := base.Open(folder)
	if errors.Is(err, os.ErrNotExist) {
		return files, nil
	} else if err != nil {
		return nil, err
	}
	defer f.Close()
	names, err := f.Readdirnames(-1)
	if err != nil {
		return nil, err
	}
	for _, name := range names {
		if !fileKey.MatchString(name) {
			continue
		}
		// (One removed meanwhile is none.)
		if info, err := base.Lstat(filepath.Join(folder, name)); err == nil && info.Mode().IsRegular() {
			files = append(files, kept{name, info.Size(), info.ModTime().Unix()})
		}
	}
	sort.Slice(files, func(a, b int) bool {
		return files[a].At > files[b].At || files[a].At == files[b].At && files[a].ID < files[b].ID
	})
	return files, nil
}

func init() {
	methods["files"] = func(folder, limits string) (string, error) {
		bytes, files, _ := strings.Cut(limits, " ")
		size, err := strconv.ParseInt(bytes, 10, 64)
		if err != nil || size < 1 || folder == "" {
			return "", invalid
		}
		most, err := strconv.Atoi(files)
		if err != nil || most < 1 {
			return "", invalid
		}
		if err = os.MkdirAll(folder, 0700); err != nil {
			return "", err
		}
		base, err := os.OpenRoot(folder)
		if err != nil {
			return "", err
		}
		go func() {
			for ; ; time.Sleep(leftAfter) {
				sweep(base)
			}
		}()
		var room places
		mounts = append(mounts, func(mux *http.ServeMux) {
			mux.HandleFunc("/files/", func(w http.ResponseWriter, r *http.Request) {
				user, err := current.user(r.Header.Get("Cookie"))
				if err != nil {
					http.Error(w, "sign in", 401)
					return
				}
				prefix := fingerprint(user)
				id := strings.TrimPrefix(r.URL.Path, "/files/")
				if r.Method == "POST" && id == "" {
					if r.Header.Get("Content-Type") != "application/octet-stream" {
						http.Error(w, "use octet-stream", 415)
						return
					}
					if err = base.MkdirAll(prefix, 0700); err != nil {
						http.Error(w, "storage", 500)
						return
					}
					if taken, err := room.take(base, prefix, most); err != nil {
						http.Error(w, "storage", 500)
						return
					} else if !taken {
						http.Error(w, fmt.Sprintf("too many files: %d at most, remove one or wait for the one under way", most), http.StatusInsufficientStorage)
						return
					}
					id = nonce(16)
					name := filepath.Join(prefix, id)
					f, err := base.OpenFile(name+underWay, os.O_CREATE|os.O_EXCL|os.O_WRONLY, 0600)
					if err != nil {
						room.leave(prefix, nil)
						http.Error(w, "storage", 500)
						return
					}
					body := &sent{Reader: http.MaxBytesReader(w, r.Body, size)}
					count, err := io.Copy(f, body)
					err = errors.Join(err, f.Close())
					if err == nil {
						err = room.leave(prefix, func() error { return base.Rename(name+underWay, name) })
					} else {
						room.leave(prefix, nil)
					}
					if err != nil {
						base.Remove(name + underWay)
						if large := (*http.MaxBytesError)(nil); errors.As(err, &large) {
							http.Error(w, "upload rejected", 413)
						} else if body.stopped != nil {
							http.Error(w, "the upload stopped before its end", http.StatusRequestTimeout)
						} else {
							http.Error(w, "storage", 500)
						}
						return
					}
					w.Header().Set("Content-Type", "application/json")
					w.WriteHeader(201)
					fmt.Fprintf(w, "{\"id\":%q,\"bytes\":%d}", id, count)
					return
				}
				if r.Method == "GET" && id == "" {
					files, err := list(base, prefix)
					if err != nil {
						http.Error(w, "storage", 500)
						return
					}
					w.Header().Set("Content-Type", "application/json")
					w.Header().Set("Cache-Control", "no-store")
					json.NewEncoder(w).Encode(map[string]any{"files": files, "most": most})
					return
				}
				if !fileKey.MatchString(id) {
					http.NotFound(w, r)
					return
				}
				path := filepath.Join(prefix, id)
				switch r.Method {
				case "GET", "HEAD":
					f, err := base.Open(path)
					if err != nil {
						http.NotFound(w, r)
						return
					}
					defer f.Close()
					info, err := f.Stat()
					if err != nil || !info.Mode().IsRegular() {
						http.NotFound(w, r)
						return
					}
					w.Header().Set("Content-Disposition", "attachment; filename="+id+".bin")
					w.Header().Set("Content-Type", "application/octet-stream")
					http.ServeContent(w, r, id, info.ModTime(), f)
				case "DELETE":
					if err = base.Remove(path); err != nil {
						http.NotFound(w, r)
						return
					}
					w.WriteHeader(204)
				default:
					http.Error(w, "method", 405)
				}
			})
		})
		return "", nil
	}
}
