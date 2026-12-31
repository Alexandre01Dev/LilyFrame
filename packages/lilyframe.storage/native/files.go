package main

import (
	"fmt"
	"io"
	"net/http"
	"os"
	"path/filepath"
	"regexp"
	"strconv"
	"strings"
)

var fileKey = regexp.MustCompile("^[a-f0-9]{32}$")

// Whether a person's folder holds `most` files or more. (Two that come at the same moment may pass together.)
func full(base *os.Root, folder string, most int) (bool, error) {
	f, err := base.Open(folder)
	if err != nil {
		return false, err
	}
	defer f.Close()
	names, err := f.Readdirnames(most)
	if err == io.EOF {
		err = nil
	}
	return len(names) >= most, err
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
					if there, err := full(base, prefix, most); err != nil {
						http.Error(w, "storage", 500)
						return
					} else if there {
						http.Error(w, "too many files", http.StatusInsufficientStorage)
						return
					}
					id = nonce(16)
					name := filepath.Join(prefix, id)
					f, err := base.OpenFile(name, os.O_CREATE|os.O_EXCL|os.O_WRONLY, 0600)
					if err != nil {
						http.Error(w, "storage", 500)
						return
					}
					count, err := io.Copy(f, http.MaxBytesReader(w, r.Body, size))
					final := f.Close()
					if err != nil || final != nil {
						base.Remove(name)
						http.Error(w, "upload rejected", 413)
						return
					}
					w.Header().Set("Content-Type", "application/json")
					w.WriteHeader(201)
					fmt.Fprintf(w, "{\"id\":%q,\"bytes\":%d}", id, count)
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
