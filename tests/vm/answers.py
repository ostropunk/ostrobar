"""answers.py FILE PROGRAM…: runs a program in a terminal of its own and answers its questions. FILE has a line for each answer:
what the question has in it (as a pattern), a tab, and the answer. They're taken in their order; a question that none is for gets Enter.
What it said goes to stdout. It ends with the program's own result, or 124 when nothing has come for a while.
"""
import os
import pty
import re
import select
import sys

# A line without a line break counts as a question when nothing more has come for this long.
STILL = 0.4
# Codes for the terminal that aren't shown as text: colours, the cursor, the title.
UNSEEN = re.compile(r"\x1b(\[[0-?]*[ -/]*[@-~]|\][^\x07\x1b]*(\x07|\x1b\\)|[()][A-Z0-9])")
# The program may be downloading packages.
PATIENCE = 240


def main():
    answers = [line.rstrip("\n").split("\t") for line in open(sys.argv[1], encoding="utf-8") if line.strip()]
    process, terminal = pty.fork()
    if process == 0:
        os.execvp(sys.argv[2], sys.argv[2:])
    line, waited = b"", 0.0
    while True:
        ready, _, _ = select.select([terminal], [], [], STILL)
        if ready:
            try:
                new = os.read(terminal, 65536)
            except OSError:         # its end
                new = b""
            if not new:
                break
            sys.stdout.buffer.write(new)
            line, waited = (line + new).rsplit(b"\n", 1)[-1], 0.0
            continue
        waited += STILL
        text = UNSEEN.sub("", line.decode(errors="replace"))
        if re.search(r"[:?\])] *$", text):
            given = answers.pop(0)[1] if answers and re.search(answers[0][0], text) else ""
            os.write(terminal, given.encode() + b"\n")
            line = b""
        elif waited > PATIENCE:
            print(f"\nnothing more came after: {text}")
            return 124
    sys.stdout.flush()
    if answers:
        print("\nnever asked:", "; ".join(one[0] for one in answers))
    return os.waitstatus_to_exitcode(os.waitpid(process, 0)[1])


sys.exit(main())
