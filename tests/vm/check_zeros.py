"""Finds the checks that can't be trusted because they want nothing: the number 0, or no text. A search that is misspelled finds nothing either, and
passes for ever. So the same script has to have another check where the same search finds something, or use expect_none, which tries it itself.
check_zeros.py FOLDER prints those that have neither, and fails if there are any."""
import re
import sys
from pathlib import Path

CHECK_START = re.compile(r"(?<![\w-])expect(?:_soon|_output_soon|_changed)?(?= [\"'])")
SEARCH = re.compile(r"""\bp?grep((?: -[\w-]+)*) (?:-- )?('[^']*'|"[^"]*"|[^\s"')|]+)""")
# checks-test.sh tries these.
TRIED_ELSEWHERE = {"running_count"}
COUNTING_FUNCTION = re.compile(r"\b\w+_(?:count|boxes)\b")


def read_word(text, start):
    """The end of the shell word that starts there, with its quotes and $(…)"""
    open_marks, i = [], start
    while i < len(text):
        mark = open_marks[-1] if open_marks else None
        if text[i] == "\\" and mark != "'":
            i += 2
            continue
        if mark == "'":
            if text[i] == "'":
                open_marks.pop()
        elif text.startswith("$(", i):
            open_marks.append("(")
            i += 1
        elif mark == text[i] == '"' or (mark == "(" and text[i] == ")"):
            open_marks.pop()
        elif text[i] in "\"'(":
            # An apostrophe in a text between double quotes is only an apostrophe.
            if not (mark == '"' and text[i] in "'("):
                open_marks.append(text[i])
        elif not open_marks and text[i] in " ;\n&|)}":
            break
        i += 1
    return i


def read_checks(script):
    """The line number and the words of each check"""
    for match in CHECK_START.finditer(script):
        words, end = [], match.end()
        while script[end : end + 1] == " " and script[end + 1 : end + 2] not in "&|}":
            start = end + 1
            end = read_word(script, start)
            words.append(script[start:end])
        yield script.count("\n", 0, match.start()) + 1, words


def split_value(value, wanted):
    """Pairs each $(…) of a value with what is wanted of it. When they can't be told apart, each of them gets all that is wanted."""
    commands, i, text = [], 0, value.strip('"')
    while (i := text.find("$(", i)) != -1:
        end = read_word(text, i)
        commands.append(text[i:end])
        i = end
    parts = wanted.strip("\"'").split(" ")
    return list(zip(commands, parts)) if len(commands) == len(parts) else [(command, wanted.strip("\"'")) for command in commands]


def find_searches(command):
    """What a command looks for: the patterns of its greps, and the functions that count something"""
    patterns = {match[2].strip("'\"") for match in SEARCH.finditer(command) if "v" not in match[1]}
    alternatives = {part for pattern in patterns for part in re.split(r"\\?\|", pattern)}
    return {re.sub(r"[\\^$]", "", part) for part in alternatives | set(COUNTING_FUNCTION.findall(command))} - {""} - TRIED_ELSEWHERE


def find_unproven(script):
    checks = [(line, words) for line, words in read_checks(script) if len(words) >= 3]
    results = [(line, words[0], *pair) for line, words in checks for pair in split_value(words[1], words[2])]
    # The command of an expect_soon is in quotes, and has no $(…) around it.
    found_texts = [re.sub(r"[\\^$]", "", " ".join(words[1:])) for _, words in checks if words[1][:1] == "'" and words[2] not in ("0", '""')]
    for _, _, command, wanted in results:
        if wanted not in ("", "0"):
            found_texts += [re.sub(r"[\\^$]", "", command), re.sub(r"[\\^$]", "", wanted)]
    for line, title, command, wanted in results:
        if wanted in ("", "0"):
            for search in sorted(find_searches(command)):
                if not any(search in text for text in found_texts):
                    yield line, title, search


if __name__ == "__main__":
    # checks-test.sh has wrong ones on purpose, to try this.
    script_paths = [path for path in sorted(Path(sys.argv[1]).glob("*.sh")) if path.name != "checks-test.sh"]
    unproven = [(path.name, *found) for path in script_paths for found in find_unproven(path.read_text())]
    for script_name, line, title, search in unproven:
        print(f"{script_name}:{line}: {title}: nothing shows that the search for {search!r} can find something")
    sys.exit(bool(unproven))
