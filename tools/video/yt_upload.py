#!/usr/bin/env python3
"""Upload a video to YouTube with an installed-app OAuth client. Standard library only.

usage: yt_upload.py CLIENT_SECRETS.json VIDEO.mp4 META.json [--token TOKEN.json]
META.json: {"title": ..., "description": ..., "tags": [...], "privacy": "public|unlisted|private", "language": "es"}
"""
import http.server, json, os, secrets, sys, urllib.parse, urllib.request, webbrowser

SCOPE = "https://www.googleapis.com/auth/youtube.upload"
secrets_path, video, meta_path = sys.argv[1:4]
token_path = sys.argv[sys.argv.index("--token") + 1] if "--token" in sys.argv else os.path.join(os.path.dirname(os.path.abspath(__file__)), "yt_token.json")
cfg = json.load(open(secrets_path))
cfg = cfg.get("installed") or cfg.get("web")
meta = json.load(open(meta_path))


def post(url, data):
    r = urllib.request.Request(url, data=urllib.parse.urlencode(data).encode())
    return json.load(urllib.request.urlopen(r, timeout=60))


def authorise():
    if os.path.exists(token_path):
        tok = json.load(open(token_path))
        new = post(cfg["token_uri"], dict(client_id=cfg["client_id"], client_secret=cfg["client_secret"],
                                          refresh_token=tok["refresh_token"], grant_type="refresh_token"))
        return new["access_token"]
    state, got = secrets.token_urlsafe(16), {}

    class H(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            q = urllib.parse.parse_qs(urllib.parse.urlparse(self.path).query)
            if q.get("state", [""])[0] == state and "code" in q:
                got["code"] = q["code"][0]
            self.send_response(200); self.send_header("Content-Type", "text/html; charset=utf-8"); self.end_headers()
            self.wfile.write("<h2>Listo. Ya puedes cerrar esta pestaña.</h2>".encode())
        def log_message(self, *a): pass

    srv = http.server.HTTPServer(("127.0.0.1", 0), H)
    redirect = f"http://127.0.0.1:{srv.server_port}"
    url = cfg["auth_uri"] + "?" + urllib.parse.urlencode(dict(
        client_id=cfg["client_id"], redirect_uri=redirect, response_type="code", scope=SCOPE,
        access_type="offline", prompt="consent", state=state))
    print("Abre esta URL y autoriza la subida a YouTube:\n\n" + url + "\n", flush=True)
    try: webbrowser.open(url)
    except Exception: pass
    while "code" not in got:
        srv.handle_request()
    tok = post(cfg["token_uri"], dict(client_id=cfg["client_id"], client_secret=cfg["client_secret"], code=got["code"],
                                      redirect_uri=redirect, grant_type="authorization_code"))
    with open(token_path, "w") as f:
        json.dump({"refresh_token": tok["refresh_token"]}, f)
    os.chmod(token_path, 0o600)
    return tok["access_token"]


access = authorise()
body = {"snippet": {"title": meta["title"], "description": meta["description"], "tags": meta.get("tags", []),
                    "categoryId": "28", "defaultLanguage": meta.get("language", "es"), "defaultAudioLanguage": meta.get("language", "es")},
        "status": {"privacyStatus": meta.get("privacy", "unlisted"), "selfDeclaredMadeForKids": False}}
size = os.path.getsize(video)
r = urllib.request.Request(
    "https://www.googleapis.com/upload/youtube/v3/videos?uploadType=resumable&part=snippet,status",
    data=json.dumps(body).encode(), method="POST",
    headers={"Authorization": f"Bearer {access}", "Content-Type": "application/json; charset=UTF-8",
             "X-Upload-Content-Type": "video/mp4", "X-Upload-Content-Length": str(size)})
session = urllib.request.urlopen(r, timeout=60).headers["Location"]
with open(video, "rb") as f:
    up = urllib.request.Request(session, data=f.read(), method="PUT",
                                headers={"Content-Type": "video/mp4", "Content-Length": str(size)})
    res = json.load(urllib.request.urlopen(up, timeout=1800))
print("https://youtu.be/" + res["id"])
