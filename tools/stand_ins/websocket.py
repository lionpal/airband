"""The server's half of a WebSocket (RFC 6455), by hand, for the stand-ins that speak one: the opening, and one
message at a time each way."""
import base64, hashlib, struct

GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"


def accept(key):
    """What the server answers a client's `sec-websocket-key` with."""
    return base64.b64encode(hashlib.sha1((key + GUID).encode()).digest()).decode()


def open_raw(conn):
    """Open one on a bare socket (no HTTP server in front): read the request, answer it. Its path."""
    head = b""
    while b"\r\n\r\n" not in head:
        more = conn.recv(1)
        if not more:
            raise ConnectionError
        head += more
    lines = head.decode().split("\r\n")
    key = next(l.split(":", 1)[1].strip() for l in lines if l.lower().startswith("sec-websocket-key"))
    conn.sendall(f"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept(key)}\r\n\r\n".encode())
    return lines[0].split(" ")[1]


def open_from(handler):
    """Open one from an `http.server` handler that was asked to: its socket."""
    handler.send_response(101)
    handler.send_header("upgrade", "websocket")
    handler.send_header("connection", "Upgrade")
    handler.send_header("sec-websocket-accept", accept(handler.headers["sec-websocket-key"]))
    handler.end_headers()
    handler.wfile.flush()
    handler.close_connection = True
    return handler.connection


def recv(conn):
    """One message: (opcode, payload), or None when the line closed. A ping is answered on the way."""
    def exactly(n):
        out = b""
        while len(out) < n:
            got = conn.recv(n - len(out))
            if not got:
                raise ConnectionError
            out += got
        return out
    try:
        data, first = b"", None
        while True:
            b1, b2 = exactly(2)
            op, n = b1 & 0x0F, b2 & 0x7F
            if n == 126:
                n = struct.unpack(">H", exactly(2))[0]
            elif n == 127:
                n = struct.unpack(">Q", exactly(8))[0]
            mask = exactly(4) if b2 & 0x80 else b"\0\0\0\0"
            payload = bytes(c ^ mask[i % 4] for i, c in enumerate(exactly(n)))
            if op == 8:
                return None
            if op == 9:
                send(conn, payload, 10)
                continue
            if op in (1, 2):
                first = op
            data += payload
            if b1 & 0x80:
                return first, data
    except (ConnectionError, OSError):
        return None


def send(conn, payload, op=1):
    data = payload.encode() if isinstance(payload, str) else payload
    n = len(data)
    head = bytes([0x80 | op]) + (bytes([n]) if n < 126 else bytes([126]) + struct.pack(">H", n) if n < 65536 else bytes([127]) + struct.pack(">Q", n))
    conn.sendall(head + data)
