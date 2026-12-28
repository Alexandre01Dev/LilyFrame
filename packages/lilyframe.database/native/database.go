package main

import (
	"context"
	"database/sql"
	"encoding/json"
	"fmt"
	_ "github.com/go-sql-driver/mysql"
	_ "github.com/lib/pq"
	_ "github.com/mattn/go-sqlite3"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"time"
)

type database struct {
	pool   *sql.DB
	kind   string
	models map[string]any
}

var current *database

func init() {
	methods["pageLimit"] = func(_, _ string) (string, error) { return strconv.Itoa(pageLimit()), nil }
	methods["clock"] = func(_, _ string) (string, error) { return strconv.FormatInt(time.Now().UnixMilli(), 10), nil }
	methods["open"] = func(_, _ string) (string, error) {
		if current != nil {
			return "", conflict
		}
		kind := os.Getenv("LILY_DRIVER")
		if kind == "" {
			kind = "sqlite3"
		}
		dsn := os.Getenv("LILY_DSN")
		if kind == "sqlite3" && dsn == "" {
			folder := "data"
			if err := os.MkdirAll(folder, 0700); err != nil {
				return "", err
			}
			dsn = filepath.Join(folder, "app.sqlite") + "?_foreign_keys=on&_busy_timeout=5000&_journal_mode=WAL"
		}
		db, err := openDB(kind, dsn)
		if err != nil {
			return "", err
		}
		current = db
		return kind, nil
	}
	methods["close"] = func(_, _ string) (string, error) {
		if current == nil {
			return "", nil
		}
		err := current.pool.Close()
		current = nil
		return "", err
	}
	methods["transaction"] = func(_, payload string) (string, error) {
		var stmts []statement
		if json.Unmarshal([]byte(payload), &stmts) != nil || len(stmts) == 0 {
			return "", invalid
		}
		return "", current.transaction(stmts, "")
	}
	methods["migrate"] = func(version, payload string) (string, error) {
		var stmts []statement
		if !idPattern.MatchString(version) || json.Unmarshal([]byte(payload), &stmts) != nil || len(stmts) == 0 {
			return "", invalid
		}
		return "", current.transaction(stmts, version)
	}
	methods["query"] = func(_, payload string) (string, error) {
		var stmt statement
		if json.Unmarshal([]byte(payload), &stmt) != nil {
			return "", invalid
		}
		ctx, cancel := timeout()
		defer cancel()
		args := make([]any, len(stmt.Values))
		for i, s := range stmt.Values {
			args[i] = s
		}
		rows, err := current.pool.QueryContext(ctx, stmt.SQL, args...)
		if err != nil {
			return "", err
		}
		defer rows.Close()
		keys, err := rows.Columns()
		if err != nil {
			return "", err
		}
		result := []map[string]any{}
		for rows.Next() {
			row, err := scan(rows, keys)
			if err != nil {
				return "", err
			}
			result = append(result, row)
		}
		if err := rows.Err(); err != nil {
			return "", err
		}
		return encode(result)
	}
}

type statement struct {
	SQL    string
	Values []string
}

func timeout() (context.Context, context.CancelFunc) {
	return context.WithTimeout(context.Background(), 10*time.Second)
}
func openDB(kind, dsn string) (*database, error) {
	if (kind != "sqlite3" && kind != "postgres" && kind != "mysql") || dsn == "" {
		return nil, invalid
	}
	pool, err := sql.Open(kind, dsn)
	if err != nil {
		return nil, err
	}
	if kind == "sqlite3" {
		pool.SetMaxOpenConns(1)
		if _, err := pool.Exec("PRAGMA foreign_keys=ON"); err != nil {
			pool.Close()
			return nil, err
		}
	} else {
		pool.SetMaxOpenConns(12)
		pool.SetConnMaxLifetime(4 * time.Minute)
	}
	db := &database{pool, kind, map[string]any{}}
	ctx, cancel := timeout()
	defer cancel()
	_, err = pool.ExecContext(ctx, "CREATE TABLE IF NOT EXISTS lily_versions (name VARCHAR(64) PRIMARY KEY, applied BIGINT NOT NULL)")
	if err != nil {
		pool.Close()
		return nil, err
	}
	return db, nil
}
func (d *database) mark(n int) string {
	if d.kind == "postgres" {
		return fmt.Sprintf("$%d", n)
	}
	return "?"
}
func (d *database) marks(n int) string {
	out := make([]string, n)
	for i := range out {
		out[i] = d.mark(i + 1)
	}
	return strings.Join(out, ",")
}
func (d *database) identity() string {
	switch d.kind {
	case "postgres":
		return "BIGSERIAL PRIMARY KEY"
	case "mysql":
		return "BIGINT PRIMARY KEY AUTO_INCREMENT"
	}
	return "INTEGER PRIMARY KEY AUTOINCREMENT"
}

// Statements are application-owned SQL. Parameters are always bound by the driver.
func (d *database) transaction(steps []statement, version string) error {
	ctx, cancel := timeout()
	defer cancel()
	tx, err := d.pool.BeginTx(ctx, nil)
	if err != nil {
		return err
	}
	defer tx.Rollback()
	if version != "" {
		var seen int
		if err = tx.QueryRowContext(ctx, "SELECT COUNT(*) FROM lily_versions WHERE name="+d.mark(1), version).Scan(&seen); err != nil {
			return err
		}
		if seen != 0 {
			return nil
		}
	}
	for _, stmt := range steps {
		args := make([]any, len(stmt.Values))
		for i, s := range stmt.Values {
			args[i] = s
		}
		if _, err = tx.ExecContext(ctx, stmt.SQL, args...); err != nil {
			return err
		}
	}
	if version != "" {
		_, err = tx.ExecContext(ctx, "INSERT INTO lily_versions(name,applied) VALUES("+d.marks(2)+")", version, time.Now().Unix())
		if err != nil {
			return err
		}
	}
	return tx.Commit()
}

type scanner interface{ Scan(...any) error }

func scan(r scanner, keys []string) (map[string]any, error) {
	items := make([]any, len(keys))
	dst := make([]any, len(items))
	for i := range items {
		dst[i] = &items[i]
	}
	if err := r.Scan(dst...); err != nil {
		return nil, err
	}
	m := map[string]any{}
	for i, k := range keys {
		v := items[i]
		if raw, ok := v.([]byte); ok {
			v = string(raw)
		}
		m[k] = v
	}
	return m, nil
}

func pageLimit() int {
	if n, e := strconv.Atoi(os.Getenv("LILY_PAGE_LIMIT")); e == nil && n > 0 && n < 1000000000 {
		return n
	}
	return 100
}
