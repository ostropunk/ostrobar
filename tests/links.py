#!/usr/bin/env python3
"""links.py: every relative link in the docs (*.md) leads somewhere: the file is there, and so is
the #anchor (a heading, as GitHub makes its anchor). Exit 1 when one doesn't.
    python3 tests/links.py"""
import re, sys, os, glob
root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
def slugs(path):
    out=set(); seen={}
    for line in open(path):
        m=re.match(r'#+\s+(.*)', line)
        if not m: continue
        t=m.group(1).strip().lower()
        t=re.sub(r'[^\w\- ]', '', t).replace(' ', '-')
        n=seen.get(t,0); seen[t]=n+1
        out.add(t if n==0 else f"{t}-{n}")
    return out
bad=0
files=glob.glob(os.path.join(root,'**/*.md'), recursive=True)
files+=glob.glob(os.path.join(root,'.claude/rules/**/*.md'), recursive=True)
files+=glob.glob(os.path.join(root,'.claude/skills/**/*.md'), recursive=True)
for f in files:
    # local notes (never committed) and other checkouts are not the docs
    if os.path.basename(f) in ('CONTINUE.md','STATE.md','CLAUDE.local.md') or '/.git/' in f: continue
    text=open(f).read()
    text=re.sub(r'```.*?```','',text,flags=re.S)
    for m in re.finditer(r'\]\(([^)\s]+)\)', text):
        link=m.group(1)
        if re.match(r'[a-z]+:', link): continue
        path,_,anchor=link.partition('#')
        target=os.path.normpath(os.path.join(os.path.dirname(f), path)) if path else f
        if not os.path.exists(target):
            print(f"{os.path.relpath(f,root)}: missing {link}"); bad+=1; continue
        if anchor and os.path.isfile(target) and target.endswith('.md') and anchor not in slugs(target):
            print(f"{os.path.relpath(f,root)}: no anchor {link}"); bad+=1
print(f"{bad} broken links" if bad else "all links lead somewhere")
sys.exit(1 if bad else 0)
