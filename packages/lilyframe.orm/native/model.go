package main

import (
	"database/sql"
	"encoding/json"
	"errors"
	"strconv"
	"strings"
)

type column struct{ Name, Type, Reference string }
type model struct {
	name      string
	columns   []column
	keys      []string
	selectSQL string
}
type argument struct {
	Owner               string
	Id, Revision, After int64
	Limit               int
	Body                json.RawMessage
	Filter              string
	Value               string
}

func init() {
	methods["map"] = func(name, payload string) (string, error) { return "", current.register(name, payload) }
	for _, verb := range []string{"create", "get", "page", "update", "remove"} {
		methods[verb] = func(name, payload string) (string, error) {
			var a argument
			m, _ := current.models[name].(*model)
			if m == nil || json.Unmarshal([]byte(payload), &a) != nil || a.Owner == "" || len(a.Owner) > 100 {
				return "", invalid
			}
			return m.run(current, verb, a)
		}
	}
}

// Prefix physical columns. SQL identifiers come exclusively from the schema at startup.
func (d *database) register(name, source string) error {
	var fields []column
	if !idPattern.MatchString(name) || json.Unmarshal([]byte(source), &fields) != nil || len(fields) == 0 {
		return invalid
	}
	m := &model{name: "lily_e_" + strings.ToLower(name), columns: fields, keys: []string{"id", "revision"}}
	parts := []string{"id " + d.identity(), "revision BIGINT NOT NULL", "owner_id VARCHAR(100) NOT NULL"}
	cols := []string{"id", "revision"}
	taken := map[string]bool{"id": true, "revision": true}
	keys := []string{}
	for _, f := range fields {
		id := strings.ToLower(f.Name)
		if !idPattern.MatchString(id) || taken[id] {
			return invalid
		}
		taken[id] = true
		typ, ok := map[string]string{"Int": "BIGINT", "Bool": "BOOLEAN", "String": "TEXT", "Float": "DOUBLE PRECISION"}[f.Type]
		if !ok {
			return invalid
		}
		if f.Reference != "" {
			target, ok := d.models[f.Reference].(*model)
			if f.Type != "Int" || !ok {
				return invalid
			}
			keys = append(keys, "FOREIGN KEY(owner_id,f_"+id+") REFERENCES "+target.name+"(owner_id,id)")
		}
		cols = append(cols, "f_"+id)
		parts = append(parts, "f_"+id+" "+typ+" NOT NULL")
		m.keys = append(m.keys, f.Name)
	}
	parts = append(parts, "UNIQUE(owner_id,id)")
	parts = append(parts, keys...)
	ctx, cancel := timeout()
	defer cancel()
	if _, err := d.pool.ExecContext(ctx, "CREATE TABLE IF NOT EXISTS "+m.name+" ("+strings.Join(parts, ",")+")"); err != nil {
		return err
	}
	m.selectSQL = "SELECT " + strings.Join(cols, ",") + " FROM " + m.name + " WHERE owner_id=" + d.mark(1)
	// Do not silently drop or rebuild a table when a field is added. A migration must run first.
	rows, err := d.pool.QueryContext(ctx, m.selectSQL+" AND 1=0", "")
	if err != nil {
		return err
	}
	rows.Close()
	d.models[name] = m
	return nil
}
func (f column) convert(raw json.RawMessage) (any, error) {
	if len(raw) == 0 || string(raw) == "null" {
		return nil, invalid
	}
	var dest any
	switch f.Type {
	case "Int":
		dest = new(int64)
	case "Bool":
		dest = new(bool)
	case "String":
		dest = new(string)
	case "Float":
		dest = new(float64)
	default:
		return nil, invalid
	}
	if json.Unmarshal(raw, dest) != nil {
		return nil, invalid
	}
	return dest, nil
}
func asInt(v any) (int64, error) {
	switch x := v.(type) {
	case int64:
		return x, nil
	case string:
		return strconv.ParseInt(x, 10, 64)
	}
	return 0, invalid
}
func (m *model) read(row scanner) (map[string]any, error) {
	out, err := scan(row, m.keys)
	if errors.Is(err, sql.ErrNoRows) {
		return nil, missing
	}
	if err != nil {
		return nil, err
	}
	for _, k := range []string{"id", "revision"} {
		out[k], err = asInt(out[k])
		if err != nil {
			return nil, err
		}
	}
	for _, c := range m.columns {
		v := out[c.Name]
		switch c.Type {
		case "Bool":
			if _, ok := v.(bool); !ok {
				n, err := asInt(v)
				if err != nil {
					return nil, err
				}
				out[c.Name] = n != 0
			}
		case "Int":
			out[c.Name], err = asInt(v)
		case "Float":
			if s, ok := v.(string); ok {
				out[c.Name], err = strconv.ParseFloat(s, 64)
			}
		}
		if err != nil {
			return nil, err
		}
	}
	return out, nil
}
func (m *model) run(d *database, verb string, a argument) (string, error) {
	ctx, cancel := timeout()
	defer cancel()
	one := m.selectSQL + " AND id=" + d.mark(2)
	if verb == "get" {
		obj, err := m.read(d.pool.QueryRowContext(ctx, one, a.Owner, a.Id))
		if err != nil {
			return "", err
		}
		return encode(obj)
	}
	if verb == "page" {
		if a.Limit < 1 || a.Limit > pageLimit() || a.After < 0 {
			return "", invalid
		}
		query := m.selectSQL + " AND id>" + d.mark(2)
		params := []any{a.Owner, a.After}
		if a.Filter != "" {
			for _, c := range m.columns {
				if c.Name == a.Filter {
					v, err := c.convert(json.RawMessage(a.Value))
					if err != nil {
						return "", err
					}
					query += " AND f_" + strings.ToLower(c.Name) + "=" + d.mark(3)
					params = append(params, v)
				}
			}
			if len(params) == 2 {
				return "", invalid
			}
		}
		rows, err := d.pool.QueryContext(ctx, query+" ORDER BY id LIMIT "+strconv.Itoa(a.Limit+1), params...)
		if err != nil {
			return "", err
		}
		defer rows.Close()
		items := []map[string]any{}
		var next int64
		for rows.Next() {
			if len(items) == a.Limit {
				next = items[len(items)-1]["id"].(int64)
				break
			}
			row, err := m.read(rows)
			if err != nil {
				return "", err
			}
			items = append(items, row)
		}
		if err := rows.Err(); err != nil {
			return "", err
		}
		return encode(map[string]any{"items": items, "next": next})
	}
	if verb != "create" && (a.Id < 1 || a.Revision < 1) {
		return "", invalid
	}
	tx, err := d.pool.BeginTx(ctx, nil)
	if err != nil {
		return "", err
	}
	defer tx.Rollback()
	if verb == "remove" {
		previous, err := m.read(tx.QueryRowContext(ctx, one, a.Owner, a.Id))
		if err != nil {
			return "", err
		}
		r, err := tx.ExecContext(ctx, "DELETE FROM "+m.name+" WHERE owner_id="+d.mark(1)+" AND id="+d.mark(2)+" AND revision="+d.mark(3), a.Owner, a.Id, a.Revision)
		if err != nil {
			return "", err
		}
		if n, err := r.RowsAffected(); err != nil || n != 1 {
			return "", conflict
		}
		if err = tx.Commit(); err != nil {
			return "", err
		}
		return encode(previous)
	}
	var obj map[string]json.RawMessage
	if json.Unmarshal(a.Body, &obj) != nil || len(obj) != len(m.columns) {
		return "", invalid
	}
	columns, values, assignments := []string{}, []any{}, []string{}
	for _, c := range m.columns {
		key := "f_" + strings.ToLower(c.Name)
		v, err := c.convert(obj[c.Name])
		if err != nil {
			return "", err
		}
		columns = append(columns, key)
		values = append(values, v)
		assignments = append(assignments, key+"="+d.mark(len(values)))
	}
	if verb == "create" {
		values = append(values, a.Owner, 1)
		stmt := "INSERT INTO " + m.name + "(" + strings.Join(columns, ",") + ",owner_id,revision) VALUES(" + d.marks(len(values)) + ")"
		if d.kind == "postgres" {
			err = tx.QueryRowContext(ctx, stmt+" RETURNING id", values...).Scan(&a.Id)
		} else {
			var result sql.Result
			result, err = tx.ExecContext(ctx, stmt, values...)
			if err == nil {
				a.Id, err = result.LastInsertId()
			}
		}
		if err != nil {
			return "", err
		}
	} else {
		n := len(values)
		values = append(values, a.Owner, a.Id, a.Revision)
		stmt := "UPDATE " + m.name + " SET " + strings.Join(assignments, ",") + ",revision=revision+1 WHERE owner_id=" + d.mark(n+1) + " AND id=" + d.mark(n+2) + " AND revision=" + d.mark(n+3)
		result, err := tx.ExecContext(ctx, stmt, values...)
		if err != nil {
			return "", err
		}
		if n, err := result.RowsAffected(); err != nil || n != 1 {
			if _, err = m.read(tx.QueryRowContext(ctx, one, a.Owner, a.Id)); err != nil {
				return "", err
			}
			return "", conflict
		}
	}
	row, err := m.read(tx.QueryRowContext(ctx, one, a.Owner, a.Id))
	if err != nil {
		return "", err
	}
	if err = tx.Commit(); err != nil {
		return "", err
	}
	return encode(row)
}
