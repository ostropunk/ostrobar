"""A mail server that only takes mail, for the tests: smtp.py PORT CERT KEY FOLDER. What it's given goes in FOLDER, a file each."""

import pathlib, socketserver, ssl, sys

port, cert, key, folder = int(sys.argv[1]), sys.argv[2], sys.argv[3], pathlib.Path(sys.argv[4])
context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
context.load_cert_chain(cert, key)


class Session(socketserver.StreamRequestHandler):
    def setup(self):
        self.request = context.wrap_socket(self.request, server_side=True)
        super().setup()

    def say(self, line):
        self.wfile.write(line.encode() + b"\r\n")

    def handle(self):
        self.say("220 made-up")
        to = []
        while line := self.rfile.readline():
            word = line.decode().strip()
            match word.split(" ")[0].upper():
                case "EHLO":
                    self.say("250-made-up"), self.say("250 AUTH PLAIN LOGIN")
                case "AUTH":
                    self.say("235 yes")
                case "RCPT":
                    to.append(word)
                    self.say("550 nobody here" if "nobody@" in word else "250 ok")
                case "DATA":
                    self.say("354 go on")
                    mail = []
                    while (line := self.rfile.readline()) not in (b".\r\n", b""):
                        mail.append(line.removeprefix(b"."))
                    number = len(list(folder.iterdir())) + 1
                    (folder / str(number)).write_bytes("\n".join(to).encode() + b"\n\n" + b"".join(mail))
                    self.say("250 taken")
                case "QUIT":
                    self.say("221 bye")
                    return
                case _:
                    self.say("250 ok")


socketserver.ThreadingTCPServer.allow_reuse_address = True
socketserver.ThreadingTCPServer(("127.0.0.1", port), Session).serve_forever()
