package main

import (
	"context"
	"crypto/tls"
	"io"
	"log"
	"net"
	"net/http"
	"net/http/httputil"
	"net/url"
	"os"
	"strings"
	"time"
)

type mount func(*http.ServeMux)

var mounts []mount
var publicOrigin string

func init() {
	methods["serve"] = func(upstream, addr string) (string, error) {
		dest, e := url.Parse(upstream)
		if e != nil || dest.Scheme != "http" || dest.Hostname() != "127.0.0.1" || dest.Port() == "" {
			return "", invalid
		}
		if configured := os.Getenv("LILY_ADDR"); configured != "" {
			addr = configured
		}
		switch os.Getenv("LILY_VISITOR") {
		case "", "connection", "forwarded":
		default:
			return "", invalid
		}
		listener, e := net.Listen("tcp", addr)
		if e != nil {
			return "", e
		}
		prepared := false
		defer func() {
			if !prepared {
				listener.Close()
			}
		}()
		cert, key := os.Getenv("LILY_CERT"), os.Getenv("LILY_KEY")
		if cert != "" || key != "" {
			pair, err := tls.LoadX509KeyPair(cert, key)
			if err != nil {
				return "", err
			}
			listener = tls.NewListener(listener, &tls.Config{MinVersion: tls.VersionTLS12, Certificates: []tls.Certificate{pair}})
			publicOrigin = "https://" + listener.Addr().String()
			if os.Getenv("LILY_DEV_HTTP") == "1" {
				return "", invalid
			}
		} else {
			if !listener.Addr().(*net.TCPAddr).IP.IsLoopback() {
				return "", denied
			}
			publicOrigin = "http://" + listener.Addr().String()
		}
		if configured := os.Getenv("LILY_PUBLIC_ORIGIN"); configured != "" {
			u, err := url.Parse(configured)
			if err != nil || u.Scheme != "https" || u.User != nil || u.Host == "" || configured != "https://"+u.Host || os.Getenv("LILY_DEV_HTTP") == "1" {
				return "", invalid
			}
			publicOrigin = configured
		}
		origin, _ := url.Parse(publicOrigin)
		proxy := &httputil.ReverseProxy{Rewrite: func(r *httputil.ProxyRequest) {
			r.SetURL(dest)
			r.Out.Header.Del("X-Lily-Identity")
			r.Out.Header.Del("X-Forwarded-Host")
		}, Transport: &http.Transport{DisableCompression: true, MaxIdleConnsPerHost: 8, ResponseHeaderTimeout: 20 * time.Second}}
		mux := http.NewServeMux()
		for _, register := range mounts {
			register(mux)
		}
		mux.Handle("/", proxy)
		signIns := newTurnstile()
		handler := http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
			start := time.Now()
			defer func() { log.Printf("request method=%s duration_ms=%d", r.Method, time.Since(start).Milliseconds()) }()
			w.Header().Set("X-Content-Type-Options", "nosniff")
			w.Header().Set("Referrer-Policy", "same-origin")
			w.Header().Set("Cache-Control", "no-store")
			w.Header().Set("X-Frame-Options", "DENY")
			if !strings.EqualFold(r.Host, origin.Host) {
				http.Error(w, "wrong host", http.StatusMisdirectedRequest)
				return
			}
			if from := r.Header.Get("Origin"); from != "" && from != publicOrigin {
				http.Error(w, "{\"error\":\"origin_denied\"}", 403)
				return
			}
			if r.Method != "GET" && r.Method != "HEAD" && r.Header.Get("Sec-Fetch-Site") == "cross-site" {
				http.Error(w, "{\"error\":\"origin_denied\"}", 403)
				return
			}
			if signsIn(r) {
				signIns.pass(w, r, mux)
				return
			}
			// Normalize unknown length bodies going to std.http. File streams use their own bound.
			if r.ContentLength < 0 && !strings.HasPrefix(r.URL.Path, "/files/") {
				body, err := io.ReadAll(http.MaxBytesReader(w, r.Body, 1<<20))
				if err != nil {
					http.Error(w, "body too large", 413)
					return
				}
				r.Body = io.NopCloser(strings.NewReader(string(body)))
				r.TransferEncoding = nil
				r.ContentLength = int64(len(body))
			}
			mux.ServeHTTP(w, r)
		})
		server := &http.Server{Handler: handler, ReadHeaderTimeout: 5 * time.Second, ReadTimeout: 45 * time.Second, IdleTimeout: 30 * time.Second, MaxHeaderBytes: 16384}
		prepared = true
		go func() {
			if err := server.Serve(listener); err != nil && err != http.ErrServerClosed {
				log.Print("gateway stopped")
			}
		}()
		methods["shutdown"] = func(_, _ string) (string, error) {
			ctx, cancel := context.WithTimeout(context.Background(), 3*time.Second)
			defer cancel()
			return "", server.Shutdown(ctx)
		}
		return publicOrigin, nil
	}
}
