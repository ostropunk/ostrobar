"""A mail server that only takes mail, for the tests: smtp.py PORT CERT KEY FOLDER. What it's given goes in FOLDER, a file each.
It refuses mail to nobody@, and takes its time for an address with "slow" in it."""

import pathlib, socketserver, ssl, sys, time

port, cert, key, folder = int(sys.argv[1]), sys.argv[2], sys.argv[3], pathlib.Path(sys.argv[4])
context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
context.load_cert_chain(cert, key)


class Session(socketserver.StreamRequestHandler):
    def setup(self):
        self.request = context.wrap_socket(self.request, server_side=True)
        super().setup()

    def reply(self, line):
        self.wfile.write(line.encode() + b"\r\n")

    def handle(self):
        self.reply("220 made-up")
        recipients = []
        while line := self.rfile.readline():
            command = line.decode().strip()
            match command.split(" ")[0].upper():
                case "EHLO":
                    self.reply("250-made-up"), self.reply("250 AUTH PLAIN LOGIN")
                case "AUTH":
                    self.reply("235 yes")
                case "RCPT":
                    recipients.append(command)
                    if "slow" in command:
                        time.sleep(4)
                    self.reply("550 nobody here" if "nobody" in command else "250 ok")
                case "DATA":
                    self.reply("354 go on")
                    mail_lines = []
                    while (line := self.rfile.readline()) not in (b".\r\n", b""):
                        mail_lines.append(line.removeprefix(b"."))
                    number = len(list(folder.iterdir())) + 1
                    (folder / str(number)).write_bytes("\n".join(recipients).encode() + b"\n\n" + b"".join(mail_lines))
                    self.reply("250 taken")
                case "QUIT":
                    self.reply("221 bye")
                    return
                case _:
                    self.reply("250 ok")


socketserver.ThreadingTCPServer.allow_reuse_address = True
socketserver.ThreadingTCPServer(("127.0.0.1", port), Session).serve_forever()
