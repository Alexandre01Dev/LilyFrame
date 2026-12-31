"""Launch isolated copies on loopback. Nothing is written to the application's actual database."""
import contextlib, http.client, json, os, secrets, selectors, subprocess, tempfile, threading, time
from pathlib import Path
from urllib.parse import urlsplit

project = Path(__file__).resolve().parents[1]
env = dict(os.environ, LILY_SIGNUP="1", LILY_DEV_HTTP="1", LILY_ADDR="127.0.0.1:0")
env.setdefault("LILY_DRIVER", "sqlite3")
env.setdefault("LILY_DSN", "db.sqlite?_foreign_keys=on")
@contextlib.contextmanager
def serve(work):
    p = subprocess.Popen([project / "build/demo"], cwd=work, env=env, text=True, stdout=subprocess.PIPE)
    try:
        with selectors.DefaultSelector() as s:
            s.register(p.stdout,selectors.EVENT_READ)
            assert s.select(8), "launch timeout"
        origin = p.stdout.readline().strip()
        address = urlsplit(origin)
        assert address.hostname == "127.0.0.1" and address.port, origin
        yield origin
    finally:
        if p.poll() is None: p.terminate()
        p.wait(timeout=8)
        p.stdout.close()

class Client:
    def __init__(self, base):
        self.base, self.cookie = base, ""
    def request(self, method, path, body=None, status=200, raw=False, origin=None):
        headers={"Cookie":self.cookie, "Content-Type":"application/json","Origin":origin or self.base}
        c = http.client.HTTPConnection(urlsplit(self.base).netloc, timeout=6)
        c.request(method,path, json.dumps(body, ensure_ascii=False).encode() if body is not None else None,headers)
        r=c.getresponse()
        if raw: return c,r
        data=r.read()
        c.close()
        assert r.status==status,(method,path,r.status,data[:160])
        if r.getheader("Set-Cookie"):
            cookie=r.getheader("Set-Cookie")
            assert "HttpOnly" in cookie and "SameSite=Strict" in cookie
            self.cookie=cookie.split(";")[0]
        return json.loads(data)

def flood(url, client):
    """A hundred invented names sign in at once: whoever is signed in is served meanwhile, and who has a name can sign in after."""
    codes = []
    def tries():
        c = http.client.HTTPConnection(urlsplit(url).netloc, timeout=20)
        c.request("POST", "/session/login", json.dumps(account()), {"Content-Type": "application/json"})
        codes.append(c.getresponse().status)
        c.close()
    crowd = [threading.Thread(target=tries) for _ in range(100)]
    for one in crowd: one.start()
    waits = []
    for _ in range(30):
        start = time.monotonic()
        client.request("GET", "/session")
        waits.append(time.monotonic() - start)
        time.sleep(0.01)
    for one in crowd: one.join()
    print(f"ok {codes.count(401)} invented names refused, {codes.count(429)} told to come later; the longest wait of who is signed in: {max(waits) * 1000:.0f} ms")
    assert set(codes) == {401, 429} and max(waits) < 0.5, (codes, waits)

def account():
    return dict(name="user"+secrets.token_hex(7),password=secrets.token_urlsafe(24))

def exercise(work):
    env["LILY_PAGE_LIMIT"]="2"
    ada=account()
    with serve(work) as url:
        a,b = Client(url),Client(url)
        assert a.request("GET","/health")=={"ok":True}
        spec=a.request("GET","/openapi.json")
        assert "put" in spec["paths"]["/notes/{id}"] and spec["components"]["schemas"]["NotePage"]["properties"]["items"]["type"]=="array"
        if os.getenv("LILY_EXTRA_TESTS")=="1":
            from openapi_spec_validator import validate
            validate(spec)
        if os.getenv("LILY_EXPORT"):
            Path(os.environ["LILY_EXPORT"]).write_text(json.dumps(spec, indent=2)+"\n")
        external = project / "build/external"
        if external.exists():
            out=subprocess.check_output([external,url],cwd=work,env=env,timeout=10)
            assert b"ok native HTTP" in out,out
        a.request("GET","/notes",status=401)
        a.request("POST","/session/new",ada,status=403,origin="https://other.invalid")
        a.request("POST","/session/new",ada)
        b.request("POST","/session/new",account())
        assert a.request("GET","/session")["name"]==ada["name"]
        flood(url, a)
        Client(url).request("POST","/session/login",ada)
        # Binary transfers and a byte range use the streaming attachment handler.
        def transfer(client,method,path,body=None,extra=None):
            h={"Content-Type":"application/octet-stream","Cookie":client.cookie}
            h.update(extra or {})
            c=http.client.HTTPConnection(urlsplit(url).netloc,timeout=5)
            c.request(method,path,body,h)
            r=c.getresponse()
            result=r.status,r.read()
            c.close()
            return result
        data=bytes(range(256))*5000
        status,result=transfer(a,"POST","/files/",data)
        assert status==201,(status,result[:80])
        uploaded=json.loads(result)
        assert uploaded["bytes"]==len(data)
        addr="/files/"+uploaded["id"]
        assert transfer(a,"GET",addr)==(200,data)
        assert transfer(a,"GET",addr,extra={"Range":"bytes=9-15"})==(206,data[9:16])
        assert transfer(b,"GET",addr)[0]==404
        assert [f["id"] for f in json.loads(transfer(a,"GET","/files/")[1])["files"]]==[uploaded["id"]]
        assert json.loads(transfer(b,"GET","/files/")[1])["files"]==[]
        assert transfer(a,"DELETE",addr)[0]==204
        assert transfer(a,"GET",addr)[0]==404
        if os.getenv("LILY_EXTRA_TESTS")=="1":
            from websockets.sync.client import connect
            socket=connect("ws://"+urlsplit(url).netloc+"/socket",origin=url,additional_headers={"Cookie":a.cookie},proxy=None,open_timeout=5)
            assert socket.recv(timeout=5)=="ready"
        stream,feed=a.request("GET","/events",raw=True)
        assert feed.status==200,feed.status
        assert feed.readline().strip()==b"data: ready"
        feed.readline()
        draft=dict(text=" First 🐸 ",done=False)
        a.request("POST","/notes",dict(text=" ",done=False),400)
        note=a.request("POST","/notes",draft,201)
        assert feed.readline().strip()==b"data: create"
        if os.getenv("LILY_EXTRA_TESTS")=="1":
            assert socket.recv(timeout=5)=="create"
            socket.close()
            print("ok validated OpenAPI and WebSocket")
        feed.close()
        stream.close()
        c,rendered=a.request("GET","/",raw=True)
        markup=rendered.read().decode()
        c.close()
        assert 'id="board"' in markup and 'First 🐸' in markup and "data-snapshot=" in markup
        assert note["revision"]==1 and note["text"]=="First 🐸",note
        path="/notes/"+str(note["id"])
        b.request("GET",path,status=404)
        assert not b.request("GET","/notes")["items"]
        for _ in range(2): assert a.request("GET",path)==note
        changed=a.request("PUT",path+"?revision=1",dict(text="Edited",done=True))
        assert changed["revision"]==2 and a.request("GET",path)==changed
        a.request("PUT",path+"?revision=1",draft,409)
        assert 'data-size="2"' in markup
        a.request("GET","/notes?limit=0",status=400)
        a.request("GET","/notes?limit=3",status=400)
        rows=a.request("GET","/notes?field=done&value=true")
        assert rows["items"]==[changed] and rows["next"]==0
        old=a.cookie
        a.request("POST","/session/logout",{})
        a.cookie=old
        a.request("GET","/session",status=401)
    with serve(work) as url:
        a=Client(url)
        a.request("POST","/session/login",ada)
        assert a.request("GET",path)==changed
        a.request("DELETE",path+"?revision=1",status=409)
        assert a.request("DELETE",path+"?revision=2")==changed
        a.request("GET",path,status=404)
        print("ok",env["LILY_DRIVER"],"accounts, roles, SSE, file streams, range, SSR, CRUD, stale revisions, isolation, cache and restart")
if __name__=="__main__":
    with tempfile.TemporaryDirectory() as work: exercise(work)
