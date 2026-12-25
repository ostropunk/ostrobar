"""answer_questions.py FILE PROGRAM…: runs a program in a terminal of its own and answers its questions. FILE has a line for each answer:
what the question has in it (as a pattern), a tab, and the answer. They're taken in their order; a question that none is for gets Enter.
What it said goes to stdout. It ends with the program's own result, or 124 when nothing has come for a while.
"""
import os
import pty
import re
import select
import sys

# A line without a line break counts as a question when nothing more has come for this long.
QUESTION_DELAY_S = 0.4
# Codes for the terminal that aren't shown as text: colours, the cursor, the title.
TERMINAL_CODES = re.compile(r"\x1b(\[[0-?]*[ -/]*[@-~]|\][^\x07\x1b]*(\x07|\x1b\\)|[()][A-Z0-9])")
# The program may be downloading packages.
OUTPUT_TIMEOUT_S = 240


def main():
    answers = [line.rstrip("\n").split("\t") for line in open(sys.argv[1], encoding="utf-8") if line.strip()]
    process, terminal = pty.fork()
    if process == 0:
        os.execvp(sys.argv[2], sys.argv[2:])
    line, waited_s = b"", 0.0
    while True:
        ready, _, _ = select.select([terminal], [], [], QUESTION_DELAY_S)
        if ready:
            try:
                chunk = os.read(terminal, 65536)
            except OSError:         # its end
                chunk = b""
            if not chunk:
                break
            sys.stdout.buffer.write(chunk)
            line, waited_s = (line + chunk).rsplit(b"\n", 1)[-1], 0.0
            continue
        waited_s += QUESTION_DELAY_S
        text = TERMINAL_CODES.sub("", line.decode(errors="replace"))
        if re.search(r"[:?\])] *$", text):
            answer = answers.pop(0)[1] if answers and re.search(answers[0][0], text) else ""
            os.write(terminal, answer.encode() + b"\n")
            line = b""
        elif waited_s > OUTPUT_TIMEOUT_S:
            print(f"\nnothing more came after: {text}")
            return 124
    sys.stdout.flush()
    if answers:
        print("\nnever asked:", "; ".join(answer[0] for answer in answers))
    return os.waitstatus_to_exitcode(os.waitpid(process, 0)[1])


sys.exit(main())
