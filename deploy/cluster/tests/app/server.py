"""A customer's app, whose variables decide what is wrong with it.

CRASH      it does not start
PASSWORD   anything but "right" and it starts, but /ready says it does not work
MESSAGE    what / answers
"""

import os
import socketserver
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

if os.environ.get("CRASH"):
    sys.exit("these variables are not usable")


class App(BaseHTTPRequestHandler):
    def do_GET(self):
        # Every request, with who made it: the tests read this to see that a release
        # being checked is asked by the cluster's probes and by nobody else.
        print(f"request {self.path} from {self.headers.get('User-Agent', '-')}")
        if self.path == "/ready":
            works = os.environ.get("PASSWORD") == "right"
            self.answer(200 if works else 503, "works" if works else "wrong password")
        else:
            self.answer(200, os.environ.get("MESSAGE", "no message"))

    def answer(self, status, body):
        self.send_response(status)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body.encode())

    def log_message(self, *args):
        pass


class Server(ThreadingHTTPServer):
    def server_bind(self):
        # Not HTTPServer's, which looks up this machine's own name first. Where nothing
        # answers for it that takes many seconds, and the tests time how long it starts.
        socketserver.TCPServer.server_bind(self)
        self.server_name, self.server_port = self.server_address[:2]


# Nothing here handles being asked to stop, and as a container's first process it is
# not stopped by default. So it takes the full thirty seconds, like many customers' apps.
Server(("", int(os.environ["PORT"])), App).serve_forever()
