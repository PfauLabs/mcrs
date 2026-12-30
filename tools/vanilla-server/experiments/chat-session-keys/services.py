import base64
import http.server
import json
import ssl
import sys

discovery, certificate, private_key, *services_keys = sys.argv[1:]
entries = [{'publicKey': base64.b64encode(open(path, 'rb').read()).decode()} for path in services_keys]
BODIES = {
    '/minecraft/client': open(discovery, 'rb').read(),
    '/publickeys': json.dumps({
        'profilePropertyKeys': entries,
        'playerCertificateKeys': entries,
        'authenticationKeys': entries,
    }).encode(),
}


class Services(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        body = BODIES.get(self.path)
        self.send_response(404 if body is None else 200)
        self.send_header('Content-Type', 'application/json')
        self.send_header('Content-Length', str(len(body or b'')))
        self.end_headers()
        self.wfile.write(body or b'')


server = http.server.ThreadingHTTPServer(('', 443), Services)
context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
context.load_cert_chain(certificate, private_key)
server.socket = context.wrap_socket(server.socket, server_side=True)
server.serve_forever()
