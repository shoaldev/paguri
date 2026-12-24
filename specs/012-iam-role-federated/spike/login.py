"""Which way of taking the SAML response does a login page accept? (012, research R1-R3)

    python3 login.py check                 every way against a page of its own; no network
    python3 login.py pipe [address]        a real page, with a PERSONAL account
    python3 login.py listener [address]
    python3 login.py plain [address]       an ordinary window; then, without one, the way "pipe"

Without an address: the sign-in page of Google. With one: the SAML 2.0 Url of an app of your own.
Uses a new browser profile and deletes it at the end. Nothing is sent to AWS, except by "plain" with
an address: there the login in the window ends at AWS, as in any browser. Prints whether
something came and its length, never what is in it. macOS and Linux; Python 3.9 and openssl.
"""
import base64, http.server, json, os, pathlib, select, shutil, ssl, subprocess, sys, tempfile, threading, time
from urllib.parse import parse_qs, urlsplit

AWS = ["https://signin.aws.amazon.com/saml*", "https://*.signin.aws.amazon.com/saml*"]
FOUND = ["/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
         "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
         "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
         "/Applications/Chromium.app/Contents/MacOS/Chromium",
         *filter(None, map(shutil.which, ["google-chrome", "microsoft-edge", "brave-browser", "chromium"]))]
BROWSER = os.environ.get("BROWSER_PATH") or next(filter(os.path.exists, FOUND), None)
COMMON = ["--no-first-run", "--no-default-browser-check"]


class Pipe:
    """Way A: DevTools over a pipe. Only requests to AWS are looked at; no page is attached to."""

    def __init__(self, folder, url, silent):
        shell = 'exec "$0" "$@" 3<&0 4>&1 0</dev/null 1>/dev/null 2>/dev/null'
        how = ["--headless=new", "--restore-last-session"] if silent else ["--no-startup-window"]
        self.process = subprocess.Popen(
            ["/bin/sh", "-c", shell, BROWSER, f"--user-data-dir={folder}", "--remote-debugging-pipe", *COMMON, *how],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        self.rest, self.number = b"", 0
        self.send("Fetch.enable", patterns=[{"urlPattern": p} for p in AWS])
        self.send("Target.setDiscoverTargets", discover=True)
        self.page = self.send("Target.createTarget", url=url, **({} if silent else {"newWindow": True}))

    def send(self, method, **params):
        self.number += 1
        message = {"id": self.number, "method": method, "params": params}
        self.process.stdin.write(json.dumps(message).encode() + b"\0")
        self.process.stdin.flush()
        return self.number

    def wait(self, seconds):
        """The form that was on its way to AWS, "closed", or None."""
        end, target = time.time() + seconds, None
        while time.time() < end:
            if b"\0" not in self.rest:
                if select.select([self.process.stdout], [], [], max(0, end - time.time()))[0]:
                    data = os.read(self.process.stdout.fileno(), 65536)
                    if not data:
                        return "closed"
                    self.rest += data
                continue
            message, self.rest = self.rest.split(b"\0", 1)
            message = json.loads(message)
            if message.get("id") == self.page:
                target = message.get("result", {}).get("targetId")
            params = message.get("params", {})
            if message.get("method") == "Fetch.requestPaused":
                self.send("Fetch.failRequest", requestId=params["requestId"], errorReason="Aborted")
                if params["request"]["method"] == "POST":
                    return params["request"].get("postData", "")
            if message.get("method") == "Target.targetDestroyed" and params.get("targetId") == target:
                return "closed"

    def end(self):
        try:
            self.send("Browser.close")
        except OSError:
            pass
        leave(self.process)


class Listener:
    """Way C: no connection to the browser. It takes our own address for the one of AWS."""

    def __init__(self, folder, url, silent):
        self.keys = tempfile.mkdtemp()
        key, cert = f"{self.keys}/key", f"{self.keys}/cert"
        subprocess.run(["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-keyout", key, "-out", cert,
                        "-days", "2", "-subj", "/CN=signin.aws.amazon.com"], check=True, capture_output=True)
        public = subprocess.run(f"openssl x509 -in '{cert}' -pubkey -noout | openssl pkey -pubin -outform der | "
                                "openssl dgst -sha256 -binary | openssl base64", shell=True, check=True,
                                capture_output=True, text=True).stdout.strip()
        self.form, came = None, threading.Event()
        self.came, this = came, self

        class Answer(http.server.BaseHTTPRequestHandler):
            log_message = lambda *_: None

            def do_POST(self):
                this.form = self.rfile.read(int(self.headers["content-length"])).decode()
                self.send_response(200)
                self.end_headers()
                self.wfile.write(b"<script>window.close()</script>Done")
                came.set()

        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Answer)
        context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        context.load_cert_chain(cert, key)
        self.server.socket = context.wrap_socket(self.server.socket, server_side=True)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        to = f"127.0.0.1:{self.server.server_port}"
        how = ["--headless=new", "--restore-last-session", url] if silent else [f"--app={url}"]
        self.process = subprocess.Popen(
            [BROWSER, f"--user-data-dir={folder}", *COMMON,
             f"--host-resolver-rules=MAP signin.aws.amazon.com:443 {to},MAP *.signin.aws.amazon.com:443 {to}",
             f"--ignore-certificate-errors-spki-list={public}", *how],
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    def wait(self, seconds):
        end = time.time() + seconds
        while time.time() < end:
            if self.came.wait(0.2):
                return self.form
            if self.process.poll() is not None:
                return "closed"

    def end(self):
        time.sleep(0.5)  # the answer of the listener
        self.process.terminate()
        leave(self.process)
        self.server.shutdown()
        shutil.rmtree(self.keys)


class Plain:
    """Way E: nothing special about the window, and no way to see what happens in it."""

    def __init__(self, folder, url):
        self.process = subprocess.Popen([BROWSER, f"--user-data-dir={folder}", *COMMON, "--window-size=500,700", f"--app={url}"],
                                        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    def end(self):
        self.process.terminate()
        leave(self.process)


def signed_in(folder):
    """Does Google keep the login without a window? Looks only at the host it ends at."""
    browser, hosts = Pipe(folder, "https://myaccount.google.com/", True), []
    try:
        end = time.time() + 20
        while time.time() < end:
            browser.send("Target.getTargets")
            time.sleep(1)
            while select.select([browser.process.stdout], [], [], 0)[0]:
                data = os.read(browser.process.stdout.fileno(), 65536)
                if not data:
                    break
                browser.rest += data
            *messages, browser.rest = browser.rest.split(b"\0")
            for message in map(json.loads, messages):
                for target in message.get("result", {}).get("targetInfos", []):
                    url = urlsplit(target["url"])
                    if target["type"] == "page" and url.scheme == "https":
                        hosts.append(url.hostname)
            if len(hosts) > 5 and len(set(hosts[-5:])) == 1:
                break
    finally:
        browser.end()
    host = hosts[-1] if hosts else "nowhere"
    print(f"  without a window  ends at {host}: {'still signed in' if host == 'myaccount.google.com' else 'NOT signed in'}")
    return host == "myaccount.google.com"


def plain(folder, url):
    print("  Sign in in the window. When you are signed in, or refused, come back and press Enter here.")
    browser = Plain(folder, url or "https://accounts.google.com/")
    try:
        input()
    finally:
        browser.end()
    if not url:
        return all([signed_in(folder) for _ in range(2)])
    return all([attempt(Pipe, folder, url, True, 30) for _ in range(3)])


def leave(process):
    try:
        process.wait(10)
    except subprocess.TimeoutExpired:
        process.kill()
        process.wait()


def told(form):
    if form in (None, "closed"):
        return {None: "nothing came in time", "closed": "the window was closed"}[form]
    form = parse_qs(form)
    webdriver = f", navigator.webdriver {form['webdriver'][0]}" if "webdriver" in form else ""
    return f"OK, {len(form.get('SAMLResponse', [''])[0])} characters{webdriver}"


def attempt(way, folder, url, silent, seconds):
    start = time.time()
    browser = way(folder, url, silent)
    try:
        form = browser.wait(seconds)
    finally:
        browser.end()
    print(f"  {'without a window' if silent else 'with a window':17} {told(form)} ({time.time() - start:.1f} s)")
    return form not in (None, "closed")


def check(way, folder):
    """The page logs in at the first visit, with a cookie that ends with the browser."""
    class Page(http.server.BaseHTTPRequestHandler):
        log_message = lambda *_: None
        first, seen, submits = True, False, True

        def do_GET(self):
            known = "sid=1" in (self.headers.get("Cookie") or "")
            Page.seen = True
            log_in = self.path == "/saml" and (known or Page.first)
            self.send_response(200)
            self.send_header("content-type", "text/html")
            if log_in:
                Page.first = False
                self.send_header("set-cookie", "sid=1")
            self.end_headers()
            self.wfile.write((
                '<form method=post action="https://signin.aws.amazon.com/saml">'
                f'<input name=SAMLResponse value="{base64.b64encode(b"x" * 9000).decode()}"><input name=webdriver></form>'
                "<script>document.forms[0].webdriver.value = navigator.webdriver;"
                f"if ({str(log_in and Page.submits).lower()}) document.forms[0].submit()</script>").encode())

    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Page)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    url = f"http://127.0.0.1:{server.server_port}/saml"
    if way is Plain:
        # The page only gives its cookie: the form would really go to AWS.
        Page.submits = False
        browser = Plain(folder, url)
        end = time.time() + 15
        while not Page.seen and time.time() < end:
            time.sleep(0.1)
        time.sleep(1)
        browser.end()
        Page.submits = True
        return all([attempt(Pipe, folder, url, True, 15) for _ in range(2)])
    return all([attempt(way, folder, url, silent, 15) for silent in (False, True, True)])


def main():
    ways = {"pipe": Pipe, "listener": Listener, "plain": Plain}
    what, url = (sys.argv + ["", ""])[1:3]
    if what not in ("check", *ways):
        sys.exit(__doc__)
    if not BROWSER:
        sys.exit("No Chrome, Edge, Brave or Chromium found; set BROWSER_PATH")
    ok = True
    for name in ways if what == "check" else [what]:
        print(name)
        folder = tempfile.mkdtemp()
        try:
            if what == "check":
                ok &= check(ways[name], folder)
            elif url and urlsplit(url).scheme != "https":
                sys.exit("The address must begin with https://")
            elif what == "plain":
                ok = plain(folder, url)
            elif url:
                print("  Log in in the window. It closes by itself.")
                if attempt(ways[name], folder, url, False, 600):
                    ok = all([attempt(ways[name], folder, url, True, 30) for _ in range(3)])
                else:
                    ok = False
            else:
                print("  Sign in in the window. Note what the page says, then close the window (or wait 10 minutes).")
                print("  If the program goes on after the window is closed, press Ctrl+C.")
                browser = ways[name](folder, "https://accounts.google.com/", False)
                try:
                    browser.wait(600)
                except KeyboardInterrupt:
                    pass
                finally:
                    browser.end()
        finally:
            shutil.rmtree(folder, ignore_errors=True)
            if pathlib.Path(folder).exists():
                print(f"  Could not delete {folder}: delete it yourself")
    sys.exit(not ok)


main()
