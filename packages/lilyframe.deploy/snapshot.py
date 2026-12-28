"""Copy an offline local SQLite store and its attachments. Always restore to a fresh directory."""
import argparse
import os
import shutil
import sqlite3
from pathlib import Path

def copy_store(source, target, revoke=False):
    source, target = source.resolve(), target.resolve()
    if not (source / "app.sqlite").is_file() or source == target or source in target.parents:
        raise SystemExit("Expected an existing data folder and a different destination outside it")
    target.mkdir(mode=0o700,parents=True,exist_ok=False)
    with sqlite3.connect((source / "app.sqlite").as_uri()+"?mode=ro", uri=True) as db:
        with sqlite3.connect(target / "app.sqlite") as other:
            db.backup(other)
            if other.execute("PRAGMA integrity_check").fetchone() != ("ok",):
                raise SystemExit("Integrity check failed")
            if revoke and other.execute("SELECT 1 FROM sqlite_master WHERE type='table' AND name='lily_sessions'").fetchone():
                other.execute("DELETE FROM lily_sessions")
    if (source / "files").exists():
        for path in [source / "files", *(source / "files").rglob("*")]:
            if path.is_symlink(): raise SystemExit("Unexpected link in attachments")
        shutil.copytree(source / "files",target / "files")

if __name__ == "__main__":
    os.umask(0o077)
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["backup","restore"])
    parser.add_argument("source",type=Path)
    parser.add_argument("target",type=Path)
    args=parser.parse_args()
    copy_store(args.source,args.target,args.action=="restore")
    print("Copied and verified",args.target)
